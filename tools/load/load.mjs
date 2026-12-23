#!/usr/bin/env node
// Load harness for oracle-escrow against a real (local sandbox) network,
// plus the backend's HTTP surface. Issue #119; see docs/LOAD_TESTING.md.
//
//   npm --prefix tools/load install
//   tools/load/sandbox.sh                      # local quickstart + deployed, initialized contract; prints env
//   node tools/load/load.mjs contract --contract C... --admin-secret S... \
//        [--questions 500] [--payers 20] [--channels 0] [--workers 25] [--quorum 5] \
//        [--amount 2500000] [--collide-every 0] [--phases submit,resolve,withdraw] [--out result.json]
//   node tools/load/load.mjs backend --url http://localhost:3000/oracle --body-template body.json \
//        [--requests 500] [--concurrency 20] [--sse-url http://localhost:3000/events] [--sse-clients 5]
//
// Concurrency model: a Stellar source account can only have one
// transaction in flight (its sequence number), so parallelism here is
// "number of distinct source accounts", exactly as it would be for real
// callers. Each payer / channel / worker runs its own queue sequentially;
// the queues run concurrently.
//
//   --channels 0   resolve() is sent with the admin as the transaction source,
//                  so every resolve() queues behind the admin's sequence number.
//   --channels N   resolve() is sent from N funded channel accounts, with the
//                  admin authorizing through a signed SorobanAuthorizationEntry
//                  (address credentials). This measures the fix for the
//                  single-admin-source bottleneck, if there is one.

import {
  Account,
  Address,
  BASE_FEE,
  Contract,
  Keypair,
  Operation,
  TransactionBuilder,
  authorizeEntry,
  nativeToScVal,
  rpc,
  scValToNative,
  xdr,
} from "@stellar/stellar-sdk";
import { writeFileSync, readFileSync } from "node:fs";
import { performance } from "node:perf_hooks";

const LOCAL_PASSPHRASE = "Standalone Network ; February 2017";

// ---------------------------------------------------------------------------
// CLI
// ---------------------------------------------------------------------------

function parseArgs(argv) {
  const [mode, ...rest] = argv;
  const o = {
    mode,
    rpc: "http://localhost:8000/rpc",
    friendbot: "http://localhost:8000/friendbot",
    passphrase: LOCAL_PASSPHRASE,
    questions: 500,
    payers: 20,
    channels: 0,
    workers: 25,
    quorum: 5,
    amount: 2_500_000,
    collideEvery: 0,
    phases: "submit,resolve,withdraw",
    requests: 500,
    concurrency: 20,
    sseClients: 0,
    pollMs: 500,
    txTimeoutS: 120,
  };
  for (let i = 0; i < rest.length; i++) {
    const k = rest[i].replace(/^--/, "").replace(/-([a-z])/g, (_, c) => c.toUpperCase());
    const v = rest[++i];
    o[k] = typeof o[k] === "number" ? Number(v) : v;
  }
  if (!["contract", "backend"].includes(mode)) usage();
  if (mode === "contract" && (!o.contract || !o.adminSecret)) usage();
  if (mode === "backend" && (!o.url || !o.bodyTemplate)) usage();
  if (o.quorum > o.workers) throw new Error("--quorum must be <= --workers");
  return o;
}

function usage() {
  console.error(readFileSync(new URL(import.meta.url)).toString().split("\n").slice(3, 11).join("\n"));
  process.exit(2);
}

// ---------------------------------------------------------------------------
// Stats
// ---------------------------------------------------------------------------

class PhaseStats {
  constructor(name) {
    this.name = name;
    this.ok = 0;
    this.errors = {};
    this.latencies = [];
    this.ledgers = new Map(); // ledger -> tx count included
    this.tryAgainLater = 0;
    this.start = 0;
    this.end = 0;
  }
  fail(kind) {
    this.errors[kind] = (this.errors[kind] ?? 0) + 1;
  }
  success(latencyMs, ledger) {
    this.ok++;
    this.latencies.push(latencyMs);
    if (ledger != null) this.ledgers.set(ledger, (this.ledgers.get(ledger) ?? 0) + 1);
  }
  summary() {
    const s = [...this.latencies].sort((a, b) => a - b);
    const q = (p) => (s.length ? s[Math.min(s.length - 1, Math.floor(p * s.length))] : null);
    const secs = (this.end - this.start) / 1000;
    const ls = [...this.ledgers.keys()];
    const span = ls.length ? Math.max(...ls) - Math.min(...ls) + 1 : 0;
    return {
      phase: this.name,
      ok: this.ok,
      errors: this.errors,
      try_again_later: this.tryAgainLater,
      wall_s: +secs.toFixed(2),
      ok_per_s: +(this.ok / Math.max(secs, 1e-9)).toFixed(3),
      latency_ms: { p50: q(0.5), p95: q(0.95), p99: q(0.99), max: s.at(-1) ?? null },
      ledgers_spanned: span,
      ok_per_ledger: span ? +(this.ok / span).toFixed(2) : null,
      max_in_one_ledger: ls.length ? Math.max(...this.ledgers.values()) : null,
    };
  }
}

function printTable(rows) {
  console.log("\n| phase | ok | errors | TRY_AGAIN_LATER | wall s | ok/s | ok/ledger | max/ledger | p50 ms | p99 ms |");
  console.log("|---|---|---|---|---|---|---|---|---|---|");
  for (const r of rows) {
    const errs = Object.entries(r.errors).map(([k, v]) => `${k}:${v}`).join(" ") || "0";
    console.log(
      `| ${r.phase} | ${r.ok} | ${errs} | ${r.try_again_later} | ${r.wall_s} | ${r.ok_per_s} | ${r.ok_per_ledger} | ${r.max_in_one_ledger} | ${r.latency_ms.p50?.toFixed(0)} | ${r.latency_ms.p99?.toFixed(0)} |`,
    );
  }
}

// ---------------------------------------------------------------------------
// Transaction plumbing
// ---------------------------------------------------------------------------

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

function contractErrorOf(text) {
  const m = String(text).match(/Error\(Contract, #(\d+)\)/);
  return m ? `contract#${m[1]}` : null;
}

// Extract a Soroban contract error code from a parsed `xdr.TransactionResult`
// (as returned by `getTransaction()` for a FAILED transaction). The result is
// a binary XDR structure, so regexing its base64 form can never match; walk the
// parsed structure instead and look for an `InvokeHostFunction` operation result
// whose `SorobanTransactionResult` carries a contract error.
function contractErrorOfResultXdr(resultXdr) {
  if (!resultXdr) return null;
  try {
    const result = typeof resultXdr.result === "function" ? resultXdr.result() : resultXdr;
    const results = result?.results?.() ?? [];
    for (const opResult of results) {
      const tr = typeof opResult.tr === "function" ? opResult.tr() : opResult;
      if (!tr || typeof tr.switch !== "function") continue;
      if (tr.switch() !== xdr.OperationType.invokeHostFunction()) continue;
      const invoke = tr.invokeHostFunctionResult?.();
      if (!invoke || typeof invoke.switch !== "function") continue;
      if (invoke.switch() !== xdr.InvokeHostFunctionResultCode.invokeHostFunctionFailed()) continue;
      const soroban = invoke.invokeHostFunctionResult?.();
      const code = soroban?.switch?.();
      if (code === xdr.InvokeHostFunctionResultCode.invokeHostFunctionFailed()) {
        // Fall through to the diagnostic events / error payload below.
      }
      const err = soroban?.error?.();
      if (err && typeof err.switch === "function") {
        const sc = err.switch();
        if (sc === xdr.ScErrorType.sceContract()) {
          const contractErr = err.contractError?.();
          if (contractErr != null) return `contract#${contractErr}`;
        }
      }
    }
  } catch {
    // Fall through to the generic bucket if the XDR shape is unexpected.
  }
  return null;
}

class Chain {
  constructor(o) {
    this.o = o;
    this.server = new rpc.Server(o.rpc, { allowHttp: o.rpc.startsWith("http://") });
    this.contract = new Contract(o.contract);
    this.seq = new Map(); // G... -> BigInt current sequence
    this.latest = { ledger: 0, at: 0 };
  }

  async fund(kp) {
    const r = await fetch(`${this.o.friendbot}?addr=${kp.publicKey()}`);
    if (!r.ok && r.status !== 400) throw new Error(`friendbot ${r.status}: ${await r.text()}`);
  }

  async latestLedger() {
    if (Date.now() - this.latest.at > 2000) {
      this.latest = { ledger: (await this.server.getLatestLedger()).sequence, at: Date.now() };
    }
    return this.latest.ledger;
  }

  async account(kp) {
    const pk = kp.publicKey();
    if (!this.seq.has(pk)) {
      const a = await this.server.getAccount(pk);
      this.seq.set(pk, BigInt(a.sequenceNumber()));
    }
    return new Account(pk, this.seq.get(pk).toString());
  }

  build(account, op) {
    return new TransactionBuilder(account, { fee: BASE_FEE, networkPassphrase: this.o.passphrase })
      .addOperation(op)
      .setTimeout(this.o.txTimeoutS)
      .build();
  }

  /// Read-only call via simulation.
  async read(kp, method, args) {
    const tx = this.build(await this.account(kp), this.contract.call(method, ...args));
    const sim = await this.server.simulateTransaction(tx);
    if (rpc.Api.isSimulationError(sim)) throw new Error(sim.error);
    return scValToNative(sim.result.retval);
  }

  /// Simulate, optionally sign auth entries for `authSigner`, assemble,
  /// send, and wait for inclusion. Records into `stats`. Never throws.
  async invoke(stats, sourceKp, method, args, { authSigner } = {}) {
    const t0 = performance.now();
    const pk = sourceKp.publicKey();
    for (let attempt = 0; attempt < 20; attempt++) {
      try {
        let op = this.contract.call(method, ...args);
        let tx = this.build(await this.account(sourceKp), op);
        let sim = await this.server.simulateTransaction(tx);
        if (rpc.Api.isSimulationError(sim)) {
          stats.fail(contractErrorOf(sim.error) ?? "simulation");
          return;
        }
        if (authSigner) {
          const until = (await this.latestLedger()) + 200;
          const signed = await Promise.all(
            (sim.result.auth ?? []).map((e) => aut

/* … truncated 8474 chars — edit only what you need near the top … */
