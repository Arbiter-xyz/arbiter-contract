//! Leaderboard (#83), reputation (#94) and stake snapshot (#82) observability state.
//!
//! These read-mostly counters are written from settlement and exposed through
//! public entry points on `OracleEscrow`.

use soroban_sdk::{Address, Env, Vec};

use crate::{
    DataKey, LeaderboardEntry, OracleEscrow, Reputation, LEADERBOARD_CAP,
};

#[contractimpl]
impl OracleEscrow {
    // ---- Issue #83: on-chain leaderboard -------------------------------
    //
    // Simplifications vs. the full issue:
    //  - Bounded top-N (LEADERBOARD_CAP = 20), not trustlessly-complete —
    //    this is a "verifiable top ranking" primitive, not a full worker
    //    directory. A worker outside the top-N is simply not listed.
    //  - Ties are broken by insertion order (earlier entry wins), so the
    //    ranking is deterministic but not strictly total-ordered by address.
    //  - The leaderboard is updated lazily on settlement; it is not a
    //    consensus-critical value and can be rebuilt from events.
    //
    // `record_resolved_credit` is the single write path: it bumps the
    // worker's resolved counter and re-inserts them into the bounded list.

    /// Record one resolved credit for `worker` and refresh the leaderboard.
    ///
    /// Called from settlement paths. Bumps the worker's resolved counter and
    /// maintains the bounded top-N leaderboard.
    pub fn record_resolved_credit(env: Env, worker: Address) {
        let mut count = Self::get_resolved_count(env.clone(), worker.clone());
        count = count.saturating_add(1);
        Self::set_persistent(&env, &DataKey::ResolvedCount(worker.clone()), &count);
        Self::update_leaderboard(&env, &worker, count);
    }

    /// Read the current bounded leaderboard (top-N by resolved count).
    pub fn read_leaderboard(env: Env) -> Vec<LeaderboardEntry> {
        Self::get_leaderboard(env)
    }

    /// Return the number of resolved credits recorded for `worker`.
    pub fn get_resolved_count(env: Env, worker: Address) -> u32 {
        Self::get_persistent(&env, &DataKey::ResolvedCount(worker)).unwrap_or(0)
    }

    // ---- Issue #94: reputation counters --------------------------------

    /// Record a reputation delta for `worker`.
    ///
    /// `delta` may be negative; the stored counter saturates at zero.
    pub fn record_reputation(env: Env, worker: Address, delta: i32) {
        let mut rep = Self::get_reputation(env.clone(), worker.clone());
        let next = if delta >= 0 {
            rep.score.saturating_add(delta as u32)
        } else {
            rep.score.saturating_sub(delta.unsigned_abs())
        };
        rep.score = next;
        rep.updates = rep.updates.saturating_add(1);
        Self::set_persistent(&env, &DataKey::Reputation(worker), &rep);
    }

    /// Return the stored reputation counters for `worker`.
    pub fn get_reputation(env: Env, worker: Address) -> Reputation {
        Self::get_persistent(&env, &DataKey::Reputation(worker)).unwrap_or(Reputation {
            score: 0,
            updates: 0,
        })
    }

    // ---- Issue #82: stake snapshots ------------------------------------

    /// Snapshot `worker`'s current stake (settled + warming) at the current
    /// ledger sequence, returning the snapshotted value.
    pub fn snapshot_stake(env: Env, worker: Address) -> u32 {
        let stake = Self::stake_info(&env, &worker);
        let value = stake.settled + stake.warming;
        let ledger = env.ledger().sequence();
        Self::set_persistent(
            &env,
            &DataKey::StakeSnapshot(worker.clone(), ledger),
            &value,
        );
        value
    }

    /// Return the stake snapshot for `worker` at `ledger`, if one was taken.
    pub fn get_historical_stake(env: Env, worker: Address, ledger: u32) -> Option<u32> {
        Self::get_persistent(&env, &DataKey::StakeSnapshot(worker, ledger))
    }
}

impl OracleEscrow {
    /// Re-insert `worker` with `count` into the bounded leaderboard.
    ///
    /// The list is kept sorted by descending count; ties keep insertion order.
    /// Workers outside the top-N are dropped.
    pub(crate) fn update_leaderboard(env: &Env, worker: &Address, count: u32) {
        let mut board = Self::get_leaderboard(env.clone());

        // Remove any existing entry for this worker.
        let mut filtered: Vec<LeaderboardEntry> = Vec::new(env);
        for entry in board.iter() {
            if entry.worker != *worker {
                filtered.push_back(entry);
            }
        }

        // Insert in descending-count order (stable: earlier entries win ties).
        let new_entry = LeaderboardEntry {
            worker: worker.clone(),
            resolved: count,
        };
        let mut inserted = false;
        let mut next: Vec<LeaderboardEntry> = Vec::new(env);
        for entry in filtered.iter() {
            if !inserted && new_entry.resolved > entry.resolved {
                next.push_back(new_entry.clone());
                inserted = true;
            }
            next.push_back(entry);
        }
        if !inserted {
            next.push_back(new_entry);
        }

        // Truncate to the bounded cap.
        let mut bounded: Vec<LeaderboardEntry> = Vec::new(env);
        for (i, entry) in next.iter().enumerate() {
            if (i as u32) >= LEADERBOARD_CAP {
                break;
            }
            bounded.push_back(entry);
        }

        board = bounded;
        Self::set_persistent(env, &DataKey::Leaderboard, &board);
    }

    /// Read the stored leaderboard, defaulting to an empty list.
    pub(crate) fn get_leaderboard(env: Env) -> Vec<LeaderboardEntry> {
        Self::get_persistent(&env, &DataKey::Leaderboard).unwrap_or_else(|| Vec::new(&env))
    }
}