use soroban_sdk::{contracttype, Address, Env, IntoVal};

use crate::ContractError;

#[contracttype]
pub enum DataKey {
    Admin,
    Token,
    Platform,
    FeeBps,
    Question(u64),
    QuestionCount,
    Asset(AssetKey),
    Owed(Address, Address),
    Stake(Address, Address),
    Balance(Address, Address),
    Position(u64, Address),
    Claimed(u64, Address),
    Disputed(u64),
    DisputeCount,
    ResolvedCount,
    TotalVolume,
    TotalFees,
    Paused,
    PauseCount,
    UnpauseCount,
    HealthCounter(u32),
    QuestionTtl(u64),
    AssetTtl(AssetKey),
    InstanceTtl,
    PersistentTtl,
    QuestionIndex(u64),
    AssetIndex(AssetKey),
    WorkerCount,
    Worker(Address),
    WorkerIndex(Address),
    WorkerStake(Address),
    WorkerOwed(Address, Address),
    WorkerBalance(Address, Address),
    WorkerPosition(u64, Address),
    WorkerClaimed(u64, Address),
    WorkerDisputed(u64),
    WorkerResolvedCount,
    WorkerTotalVolume,
    WorkerTotalFees,
    WorkerPaused,
    WorkerPauseCount,
    WorkerUnpauseCount,
    WorkerHealthCounter(u32),
    WorkerQuestionTtl(u64),
    WorkerAssetTtl(AssetKey),
    WorkerInstanceTtl,
    WorkerPersistentTtl,
    WorkerQuestionIndex(u64),
    WorkerAssetIndex(AssetKey),
    WorkerCountKey,
    WorkerKey(Address),
    WorkerIndexKey(Address),
    WorkerStakeKey(Address),
    WorkerOwedKey(Address, Address),
    WorkerBalanceKey(Address, Address),
    WorkerPositionKey(u64, Address),
    WorkerClaimedKey(u64, Address),
    WorkerDisputedKey(u64),
    WorkerResolvedCountKey,
    WorkerTotalVolumeKey,
    WorkerTotalFeesKey,
    WorkerPausedKey,
    WorkerPauseCountKey,
    WorkerUnpauseCountKey,
    WorkerHealthCounterKey(u32),
    WorkerQuestionTtlKey(u64),
    WorkerAssetTtlKey(AssetKey),
    WorkerInstanceTtlKey,
    WorkerPersistentTtlKey,
    WorkerQuestionIndexKey(u64),
    WorkerAssetIndexKey(AssetKey),
}

#[contracttype]
pub enum AssetKey {
    QuestionToken(u64),
    /// #30: per-asset legs `(token, amount)` of a basket question. Present
    /// only for questions opened with submit_basket().
    QuestionLeg(u64, u32),
    QuestionLegCount(u64),
    Token(u64),
    TokenCount(u64),
    TokenIndex(u64, u32),
    TokenBalance(u64, Address),
    TokenStake(u64, Address),
    TokenOwed(u64, Address),
    TokenClaimed(u64, Address),
    TokenPosition(u64, Address),
    TokenDisputed(u64),
    TokenResolvedCount(u64),
    TokenTotalVolume(u64),
    TokenTotalFees(u64),
    TokenPaused(u64),
    TokenPauseCount(u64),
    TokenUnpauseCount(u64),
    TokenHealthCounter(u64, u32),
    TokenQuestionTtl(u64),
    TokenAssetTtl(u64),
    TokenInstanceTtl(u64),
    TokenPersistentTtl(u64),
    TokenQuestionIndex(u64),
    TokenAssetIndex(u64),
    TokenCountKey(u64),
    TokenKey(u64, u32),
    TokenIndexKey(u64, u32),
    TokenBalanceKey(u64, Address),
    TokenStakeKey(u64, Address),
    TokenOwedKey(u64, Address),
    TokenClaimedKey(u64, Address),
    TokenPositionKey(u64, Address),
    TokenDisputedKey(u64),
    TokenResolvedCountKey(u64),
    TokenTotalVolumeKey(u64),
    TokenTotalFeesKey(u64),
    TokenPausedKey(u64),
    TokenPauseCountKey(u64),
    TokenUnpauseCountKey(u64),
    TokenHealthCounterKey(u64, u32),
    TokenQuestionTtlKey(u64),
    TokenAssetTtlKey(u64),
    TokenInstanceTtlKey(u64),
    TokenPersistentTtlKey(u64),
    TokenQuestionIndexKey(u64),
    TokenAssetIndexKey(u64),
}

pub(crate) fn counter(env: &Env, key: &DataKey) -> u32 {
    env.storage().instance().get(key).unwrap_or(0)
}

/// #110 health counters saturate rather than trap: they are
pub(crate) fn bump_counter(env: &Env, key: &DataKey) -> u32 {
    let next = counter(env, key).saturating_add(1);
    env.storage().instance().set(key, &next);
    next
}

pub(crate) fn drop_counter(env: &Env, key: &DataKey) -> u32 {
    let next = counter(env, key).saturating_sub(1);
    env.storage().instance().set(key, &next);
    next
}

pub(crate) fn owed_key(
    env: &Env,
    token: &Address,
    worker: &Address,
) -> Result<soroban_sdk::Val, ContractError> {
    let _ = env;
    Ok(DataKey::Owed(token.clone(), worker.clone()).into_val(env))
}

pub(crate) fn stake_key(
    env: &Env,
    token: &Address,
    worker: &Address,
) -> Result<soroban_sdk::Val, ContractError> {
    let _ = env;
    Ok(DataKey::Stake(token.clone(), worker.clone()).into_val(env))
}

pub(crate) fn balance_key(
    env: &Env,
    token: &Address,
    worker: &Address,
) -> Result<soroban_sdk::Val, ContractError> {
    let _ = env;
    Ok(DataKey::Balance(token.clone(), worker.clone()).into_val(env))
}

pub(crate) fn set_persistent<K: IntoVal<Env, soroban_sdk::Val>, V: IntoVal<Env, soroban_sdk::Val>>(
    env: &Env,
    key: &K,
    value: &V,
) {
    env.storage().persistent().set(key, value);
}

pub(crate) fn set_or_remove<K: IntoVal<Env, soroban_sdk::Val>, V: IntoVal<Env, soroban_sdk::Val>>(
    env: &Env,
    key: &K,
    value: &Option<V>,
) {
    match value {
        Some(v) => env.storage().persistent().set(key, v),
        None => env.storage().persistent().remove(key),
    }
}

pub(crate) fn extend_persistent<K: IntoVal<Env, soroban_sdk::Val>>(
    env: &Env,
    key: &K,
    ttl: u32,
) {
    env.storage().persistent().extend_ttl(key, ttl, ttl);
}

pub(crate) fn extend_question_ttl(env: &Env, question_id: u64, ttl: u32) {
    let key = DataKey::Question(question_id);
    env.storage().persistent().extend_ttl(&key, ttl, ttl);
}

pub(crate) fn extend_asset_ttl(env: &Env, asset_key: &AssetKey, ttl: u32) {
    let key = DataKey::Asset(asset_key.clone());
    env.storage().persistent().extend_ttl(&key, ttl, ttl);
}

pub(crate) fn bump_instance(env: &Env, ttl: u32) {
    env.storage().instance().extend_ttl(ttl, ttl);
}