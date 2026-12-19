#!/usr/bin/env node
// End-to-end smoke test on Stellar testnet with real transactions.
//
// Exercises the core user moments of the oracle_escrow contract on a fresh
// deploy:
//   1. stake -> submit -> resolve -> withdraw (balance assertions)
//   2. submit with a small timeout -> wait -> refund_timeout by a third party
//   3. deposit -> charge -> withdraw_balance
//   4. set_paused(true) -> submit fails with ContractPaused, withdraw still works
//
// No secrets required: all accounts are generated and funded via friendbot.
// Prints every transaction hash and exits non-zero on any assertion failure.
//
// Usage:
//   node tools/testnet/smoke.mjs
//
// Environment overrides (optional):
//   STELLAR_RPC_URL   default https://soroban-testnet.stellar.org
//   STELLAR_NETWORK   default testnet
//   WASM_PATH         default ../../target/wasm32-unknown-unknown/release/oracle_escrow.wasm
//   TIMEOUT_LEDGERS   default 20 (ledgers for the refund_timeout scenario)

import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import {
  Address,
  Asset,
  Contract,
  Keypair,
  Networks,
  Operation,
  StrKey,
  TransactionBuilder,
  nativeToScVal,
  scValToNative,
  xdr,
} from '@stellar/stellar-sdk';
import { Server as SorobanRpc } from '@stellar/stellar-sdk/rpc';

const __dirname = dirname(fileURLToPath(import.meta.url));

const RPC_URL = process.env.STELLAR_RPC_URL ?? 'https://soroban-testnet.stellar.org';
const NETWORK_PASSPHRASE = process.env.STELLAR_NETWORK === 'futurenet'
  ? Networks.FUTURENET
  : Networks.TESTNET;
const FRIENDBOT_URL = process.env.FRIENDBOT_URL ?? 'https://friendbot.stellar.org';
const WASM_PATH = process.env.WASM_PATH
  ?? resolve(__dirname, '../../target/wasm32-unknown-unknown/release/oracle_escrow.wasm');
const TIMEOUT_LEDGERS = Number(process.env.TIMEOUT_LEDGERS ?? 20);

const server = new SorobanRpc(RPC_URL);

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

function log(msg) {
  console.log(msg);
}

function assert(cond, msg) {
  if (!cond) {
    throw new Error(`ASSERTION FAILED: ${msg}`);
  }
}

function assertEqual(actual, expected, msg) {
  const a = String(actual);
  const e = String(expected);
  if (a !== e) {
    throw new Error(`ASSERTION FAILED: ${msg} (expected ${e}, got ${a})`);
  }
}

async function sleep(ms) {
  return new Promise((r) => setTimeout(r, ms));
}

async function fundWithFriendbot(publicKey) {
  const url = `${FRIENDBOT_URL}/?addr=${encodeURIComponent(publicKey)}`;
  let lastErr;
  for (let attempt = 1; attempt <= 5; attempt++) {
    try {
      const res = await fetch(url);
      if (res.ok) return;
      const body = await res.text().catch(() => '');
      lastErr = new Error(`friendbot ${res.status}: ${body}`);
    } catch (err) {
      lastErr = err;
    }
    await sleep(1000 * attempt);
  }
  throw new Error(`friendbot funding failed for ${publicKey}: ${lastErr?.message}`);
}

async function newFundedKeypair(label) {
  const kp = Keypair.random();
  await fundWithFriendbot(kp.publicKey());
  log(`  ${label}: ${kp.publicKey()}`);
  return kp;
}

async function waitForTx(hash, { timeoutMs = 60_000 } = {}) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    const tx = await server.getTransaction(hash);
    if (tx.status === 'SUCCESS') return tx;
    if (tx.status === 'FAILED') {
      throw new Error(`transaction ${hash} failed: ${JSON.stringify(tx.resultXdr ?? tx)}`);
    }
    await sleep(1000);
  }
  throw new Error(`timed out waiting for transaction ${hash}`);
}

async function submitTx(sourceKp, buildOps, { fee = '1000000' } = {}) {
  const account = await server.getAccount(sourceKp.publicKey());
  const tx = new TransactionBuilder(account, {
    fee,
    networkPassphrase: NETWORK_PASSPHRASE,
  })
    .addOperation(buildOps)
    .setTimeout(60)
    .build();

  const prepared = await server.prepareTransaction(tx);
  prepared.sign(sourceKp);

  const sendResp = await server.sendTransaction(prepared);
  if (sendResp.status === 'ERROR') {
    throw new Error(`sendTransaction error: ${JSON.stringify(sendResp.errorResult ?? sendResp)}`);
  }
  const hash = sendResp.hash;
  log(`  tx: ${hash}`);
  const result = await waitForTx(hash);
  return { hash, result };
}

async function invokeContract(sourceKp, contractId, method, args = []) {
  const contract = new Contract(contractId);
  const op = contract.call(method, ...args);
  return submitTx(sourceKp, op);
}

async function readContract(contractId, method, args = []) {
  const contract = new Contract(contractId);
  const op = contract.call(method, ...args);
  const account = await server.getAccount(Keypair.random().publicKey()).catch(() => null);
  // Use a simulated transaction to read state without needing a funded source.
  // Fall back to a dummy source if getAccount fails.
  const source = account ?? { accountId: () => Keypair.random().publicKey(), sequenceNumber: () => '0' };
  const tx = new TransactionBuilder(source, {
    fee: '100',
    networkPassphrase: NETWORK_PASSPHRASE,
  })
    .addOperation(op)
    .setTimeout(30)
    .build();
  const sim = await server.simulateTransaction(tx);
  if (sim.error) {
    throw new Error(`simulate ${method} failed: ${sim.error}`);
  }
  if (!sim.result) {
    throw new Error(`simulate ${method} returned no result`);
  }
  return scValToNative(sim.result.retval);
}

async function getTokenBalance(tokenId, accountPublicKey) {
  const contract = new Contract(tokenId);
  const op = contract.call(
    'balance',
    Address.fromString(accountPublicKey).toScVal(),
  );
  const source = { accountId: () => Keypair.random().publicKey(), sequenceNumber: () => '0' };
  const tx = new TransactionBuilder(source, {
    fee: '100',
    networkPassphrase: NETWORK_PASSPHRASE,
  })
    .addOperation(op)
    .setTimeout(30)
    .build();
  const sim = await server.simulateTransaction(tx);
  if (sim.error) throw new Error(`token balance simulate failed: ${sim.error}`);
  return BigInt(scValToNative(sim.result.retval));
}

// ---------------------------------------------------------------------------
// Main
// ---------------------------------------------------------------------------

async function main() {
  log('=== oracle_escrow testnet smoke test ===');
  log(`RPC: ${RPC_URL}`);
  log(`WASM: ${WASM_PATH}`);

  const wasm = readFileSync(WASM_PATH);
  log(`WASM size: ${wasm.length} bytes`);

  log('\n[1/6] Creating and funding accounts...');
  const admin = await newFundedKeypair('admin');
  const payer = await newFundedKeypair('payer');
  const worker = await newFundedKeypair('worker');
  const platform = await newFundedKeypair('platform');
  const thirdParty = await newFundedKeypair('thirdParty');

  log('\n[2/6] Deploying test Stellar Asset Contract...');
  // Create a custom asset issued by admin; the SAC is deployed via the
  // asset contract address derivation.
  const asset = new Asset('SMOKE', admin.publicKey());
  const tokenId = asset.contractId(NETWORK_PASSPHRASE);
  log(`  token contract: ${tokenId}`);

  // Deploy the SAC by invoking a no-op (the SAC is lazily deployed on first use).
  // Mint some tokens to payer and worker by having admin issue a payment.
  // First, establish trustlines / balances via the SAC's `mint` isn't available
  // for classic assets; instead use the issuer's `transfer` after minting via
  // a classic payment. For simplicity, use the SAC `transfer` from admin.
  // Admin is the issuer, so admin can mint by sending a classic payment to self
  // is not needed; the SAC allows the issuer to mint via `mint`? No — for a
  // classic asset SAC, the issuer's balance is implicit. We transfer from admin.
  await submitTx(admin, Operation.invokeContractFunction({
    contract: tokenId,
    function: 'transfer',
    args: [
      Address.fromString(admin.publicKey()).toScVal(),
      Address.fromString(payer.publicKey()).toScVal(),
      nativeToScVal(1_000_000n, { type: 'i128' }),
    ],
  }));
  await submitTx(admin, Operation.invokeContractFunction({
    contract: tokenId,
    function: 'transfer',
    args: [
      Address.fromString(admin.publicKey()).toScVal(),
      Address.fromString(worker.publicKey()).toScVal(),
      nativeToScVal(1_000_000n, { type: 'i128' }),
    ],
  }));
  await submitTx(admin, Operation.invokeContractFunction({
    contract: tokenId,
    function: 'transfer',
    args: [
      Address.fromString(admin.publicKey()).toScVal(),
      Address.fromString(platform.publicKey()).toScVal(),
      nativeToScVal(1_000_000n, { type: 'i128' }),
    ],
  }));

  log('\n[3/6] Deploying oracle_escrow contract...');
  const wasmHash = await (async () => {
    const account = await server.getAccount(admin.publicKey());
    const tx = new TransactionBuilder(account, {
      fee: '1000000',
      networkPassphrase: NETWORK_PASSPHRASE,
    })
      .addOperation(Operation.uploadContractWasm({ wasm }))
      .setTimeout(60)
      .build();
    const prepared = await server.prepareTransaction(tx);
    prepared.sign(admin);
    const sendResp = await server.sendTransaction(prepared);
    if (sendResp.status === 'ERROR') {
      throw new Error(`upload wasm error: ${JSON.stringify(sendResp.errorResult ?? sendResp)}`);
    }
    log(`  upload tx: ${sendResp.hash}`);
    const result = await waitForTx(sendResp.hash);
    // Extract the wasm hash from the result.
    const retval = result.resultXdr?.invokeHostFunctionResult?.()?.success?.()?.returnValue?.();
    if (!retval) {
      throw new Error('could not extract wasm hash from upload result');
    }
    return retval.bytes();
  })();
  log(`  wasm hash: ${Buffer.from(wasmHash).toString('hex')}`);

  const contractId = await (async () => {
    const account = await server.getAccount(admin.publicKey());
    const tx = new TransactionBuilder(account, {
      fee: '1000000',
      networkPassphrase: NETWORK_PASSPHRASE,
    })
      .addOperation(Operation.createCustomContract({
        address: Address.fromString(admin.publicKey()),
        wasmHash,
        salt: Buffer.from(Keypair.random().rawPublicKey()),
      }))
      .setTimeout(60)
      .build();
    const prepared = await server.prepareTransaction(tx);
    prepared.sign(admin);
    const sendResp = await server.sendTransaction(prepared);
    if (sendResp.status === 'ERROR') {
      throw new Error(`create contract error: ${JSON.stringify(sendResp.errorResult ?? sendResp)}`);
    }
    log(`  create contract tx: ${sendResp.hash}`);
    const result = await waitForTx(sendResp.hash);
    const retval = result.resultXdr?.invokeHostFunctionResult?.()?.success?.()?.returnValue?.();
    if (!retval) {
      throw new Error('could not extract contract id from create result');
    }
    return Address.fromScVal(retval).toString();
  })();
  log(`  contract id: ${contractId}`);

  // Constructor args: admin, token, platform, timeout_ledgers
  await invokeContract(admin, contractId, 'constructor', [
    Address.fromString(admin.publicKey()).toScVal(),
    Address.fromString(tokenId).toScVal(),
    Address.fromString(platform.publicKey()).toScVal(),
    nativeToScVal(TIMEOUT_LEDGERS, { type: 'u32' }),
  ]);
  log('  constructor invoked');

  // -------------------------------------------------------------------------
  // Scenario 1: stake -> submit -> resolve -> withdraw
  // -------------------------------------------------------------------------
  log('\n[4/6] Scenario 1: stake -> submit -> resolve -> withdraw');
  const stakeAmount = 100_000n;
  const rewardAmount = 50_000n;

  const payerBefore1 = await getTokenBalance(tokenId, payer.publicKey());
  const workerBefore1 = await getTokenBalance(tokenId, worker.publicKey());

  // stake
  await invokeContract(payer, contractId, 'stake', [
    Address.fromString(payer.publicKey()).toScVal(),
    nativeToScVal(stakeAmount, { type: 'i128' }),
  ]);
  const payerAfterStake = await getTokenBalance(tokenId, payer.publicKey());
  assertEqual(payerBefore1 - payerAfterStake, stakeAmount, 'payer balance decreased by stake');

  // submit
  const questionId = await (async () => {
    const contract = new Contract(contractId);
    const op = contract.call(
      'submit',
      Address.fromString(payer.publicKey()).toScVal(),
      nativeToScVal('smoke question', { type: 'string' }),
      nativeToScVal(rewardAmount, { type: 'i128' }),
    );
    const { result } = await submitTx(payer, op);
    const retval = result.resultXdr?.invokeHostFunctionResult?.()?.success?.()?.returnValue?.();
    return scValToNative(retval);
  })();
  log(`  question id: ${questionId}`);

  // resolve
  await invokeContract(admin, contractId, 'resolve', [
    nativeToScVal(questionId, { type: 'u64' }),
    Address.fromString(worker.publicKey()).toScVal(),
  ]);

  // withdraw
  await invokeContract(worker, contractId, 'withdraw', [
    Address.fromString(worker.publicKey()).toScVal(),
  ]);
  const workerAfter1 = await getTokenBalance(tokenId, worker.publicKey());
  assert(workerAfter1 > workerBefore1, 'worker balance increased after withdraw');
  log(`  worker balance: ${workerBefore1} -> ${workerAfter1}`);

  // -------------------------------------------------------------------------
  // Scenario 2: submit with small timeout -> wait -> refund_timeout
  // -------------------------------------------------------------------------
  log('\n[5/6] Scenario 2: submit -> timeout -> refund_timeout');
  const payerBefore2 = await getTokenBalance(tokenId, payer.publicKey());

  const questionId2 = await (async () => {
    const contract = new Contract(contractId);
    const op = contract.call(
      'submit',
      Address.fromString(payer.publicKey()).toScVal(),
      nativeToScVal('smoke timeout question', { type: 'string' }),
      nativeToScVal(10_000n, { type: 'i128' }),
    );
    const { result } = await submitTx(payer, op);
    const retval = result.resultXdr?.invokeHostFunctionResult?.()?.success?.()?.returnValue?.();
    return scValToNative(retval);
  })();
  log(`  question id: ${questionId2}`);

  // Wait for the timeout to elapse (TIMEOUT_LEDGERS ledgers ~ 5s each).
  const waitMs = TIMEOUT_LEDGERS * 5000 + 5000;
  log(`  waiting ${waitMs}ms for timeout...`);
  await sleep(waitMs);

  // Third party triggers refund_timeout.
  await invokeContract(thirdParty, contractId, 'refund_timeout', [
    nativeToScVal(questionId2, { type: 'u64' }),
  ]);
  const payerAfter2 = await getTokenBalance(tokenId, payer.publicKey());
  assert(payerAfter2 > payerBefore2, 'payer balance increased after refund_timeout');
  log(`  payer balance: ${payerBefore2} -> ${payerAfter2}`);

  // -------------------------------------------------------------------------
  // Scenario 3: deposit -> charge -> withdraw_balance
  // -------------------------------------------------------------------------
  log('\n[6/6] Scenario 3: deposit -> charge -> withdraw_balance');
  const depositAmount = 50_000n;
  const chargeAmount = 20_000n;

  const payerBefore3 = await getTokenBalance(tokenId, payer.publicKey());
  await invokeContract(payer, contractId, 'deposit', [
    Address.fromString(payer.publicKey()).toScVal(),
    nativeToScVal(depositAmount, { type: 'i128' }),
  ]);
  const payerAfterDeposit = await getTokenBalance(tokenId, payer.publicKey());
  assertEqual(payerBefore3 - payerAfterDeposit, depositAmount, 'payer balance decreased by deposit');

  await invokeContract(admin, contractId, 'charge', [
    Address.fromString(payer.publicKey()).toScVal(),
    nativeToScVal(chargeAmount, { type: 'i128' }),
  ]);

  await invokeContract(payer, contractId, 'withdraw_balance', [
    Address.fromString(payer.publicKey()).toScVal(),
  ]);
  const payerAfterWithdraw = await getTokenBalance(tokenId, payer.publicKey());
  assert(
    payerAfterWithdraw > payerAfterDeposit,
    'payer balance increased after withdraw_balance',
  );
  log(`  payer balance: ${payerAfterDeposit} -> ${payerAfterWithdraw}`);

  // -------------------------------------------------------------------------
  // Scenario 4: set_paused(true) -> submit fails with ContractPaused, withdraw works
  // -------------------------------------------------------------------------
  log('\n[7/7] Scenario 4: set_paused(true) -> submit fails, withdraw works');
  await invokeContract(admin, contractId, 'set_paused', [
    nativeToScVal(true, { type: 'bool' }),
  ]);

  // submit should fail with ContractPaused.
  let submitFailed = false;
  try {
    const contract = new Contract(contractId);
    const op = contract.call(
      'submit',
      Address.fromString(payer.publicKey()).toScVal(),
      nativeToScVal('paused question', { type: 'string' }),
      nativeToScVal(1_000n, { type: 'i128' }),
    );
    await submitTx(payer, op);
  } catch (err) {
    submitFailed = true;
    assert(
      /ContractPaused|paused/i.test(String(err.message)),
      `submit failed with unexpected error: ${err.message}`,
    );
    log(`  submit correctly failed: ${err.message}`);
  }
  assert(submitFailed, 'submit should have failed while paused');

  // withdraw should still work.
  const workerBefore4 = await getTokenBalance(tokenId, worker.publicKey());
  await invokeContract(worker, contractId, 'withdraw', [
    Address.fromString(worker.publicKey()).toScVal(),
  ]);
  const workerAfter4 = await getTokenBalance(tokenId, worker.publicKey());
  assert(workerAfter4 >= workerBefore4, 'worker withdraw works while paused');
  log(`  worker balance: ${workerBefore4} -> ${workerAfter4}`);

  // Unpause for cleanliness.
  await invokeContract(admin, contractId, 'set_paused', [
    nativeToScVal(false, { type: 'bool' }),
  ]);

  log('\n=== ALL SMOKE TESTS PASSED ===');
}

main().catch((err) => {
  console.error('\nSMOKE TEST FAILED:', err);
  process.exit(1);
});