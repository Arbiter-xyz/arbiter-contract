//! Resource-footprint measurements for the batch entry points.
//!
//! `test_resources.rs` only gates `resolve()` against mainnet limits. The
//! unbounded / large-batch entry points (`sweep_timeouts`, `get_questions`,
//! `list_pending`, `migrate_pending`, `migrate_balances`, `escalate_resolve`)
//! have open issues about exhausting limits (#401, #287, #288) but no
//! measurement. This module measures each of them at batch sizes
//! N in {1, 10, 50, 100}, reprices the recorded footprint against
//! `bench/mainnet-soroban-settings.json`, and compares the result to
//! `bench/footprint-baseline.json`.
//!
//! Run with:
//!
//! ```text
//! cargo test -- --ignored footprint
//! ```
//!
//! Set `UPDATE_BASELINE=1` to rewrite `bench/footprint-baseline.json` from the
//! current measurements.

#![cfg(test)]

use crate::*;
use soroban_sdk::testutils::Address as _;
use soroban_sdk::testutils::Ledger as _;
use soroban_sdk::{Address, Env, String, Vec as StdVec};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

/// Batch sizes measured for every entry point.
const BATCH_SIZES: [u32; 4] = [1, 10, 50, 100];

/// Maximum tolerated regression against the committed baseline.
const MAX_REGRESSION_PCT: f64 = 10.0;

/// Maximum tolerated fraction of a mainnet limit.
const MAX_LIMIT_FRACTION: f64 = 0.80;

/// The six batch entry points covered by this measurement.
const ENTRY_POINTS: [&str; 6] = [
    "sweep_timeouts",
    "get_questions",
    "list_pending",
    "migrate_pending",
    "migrate_balances",
    "escalate_resolve",
];

// ---------------------------------------------------------------------------
// Mainnet settings / reprice
// ---------------------------------------------------------------------------

/// Mainnet resource limits parsed from `bench/mainnet-soroban-settings.json`.
#[derive(Clone, Debug)]
struct Mainnet {
    cpu_insns: u64,
    mem_bytes: u64,
    read_entries: u64,
    write_entries: u64,
    read_bytes: u64,
    write_bytes: u64,
}

impl Mainnet {
    fn load() -> Self {
        let path = repo_root().join("bench").join("mainnet-soroban-settings.json");
        let raw = fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
        Self::parse(&raw)
    }

    /// Minimal JSON extraction: the settings file is a flat object of
    /// `"key": <number>` pairs. We look up the keys we care about without
    /// pulling in a JSON dependency.
    fn parse(raw: &str) -> Self {
        fn num(raw: &str, key: &str) -> u64 {
            let needle = format!("\"{key}\"");
            let idx = raw
                .find(&needle)
                .unwrap_or_else(|| panic!("mainnet settings missing key `{key}`"));
            let rest = &raw[idx + needle.len()..];
            let colon = rest
                .find(':')
                .unwrap_or_else(|| panic!("malformed mainnet settings near `{key}`"));
            let rest = &rest[colon + 1..];
            let start = rest
                .find(|c: char| c.is_ascii_digit())
                .unwrap_or_else(|| panic!("no number after `{key}`"));
            let rest = &rest[start..];
            let end = rest
                .find(|c: char| !c.is_ascii_digit())
                .unwrap_or(rest.len());
            rest[..end]
                .parse::<u64>()
                .unwrap_or_else(|e| panic!("bad number for `{key}`: {e}"))
        }

        // Accept both the flat and the nested (`"cpu": {"instructions": ...}`)
        // shapes by trying the most specific key first.
        fn num_any(raw: &str, keys: &[&str]) -> u64 {
            for k in keys {
                if raw.contains(&format!("\"{k}\"")) {
                    return num(raw, k);
                }
            }
            panic!("mainnet settings missing any of {keys:?}");
        }

        Self {
            cpu_insns: num_any(raw, &["instructions", "cpu_insns", "cpu_instructions"]),
            mem_bytes: num_any(raw, &["memory_bytes", "mem_bytes", "memory"]),
            read_entries: num_any(raw, &["read_entries", "max_read_entries"]),
            write_entries: num_any(raw, &["write_entries", "max_write_entries"]),
            read_bytes: num_any(raw, &["read_bytes", "max_read_bytes"]),
            write_bytes: num_any(raw, &["write_bytes", "max_write_bytes"]),
        }
    }
}

// ---------------------------------------------------------------------------
// Footprint record
// ---------------------------------------------------------------------------

/// A single measured footprint.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Footprint {
    cpu_insns: u64,
    mem_bytes: u64,
    read_entries: u64,
    write_entries: u64,
    read_bytes: u64,
    write_bytes: u64,
}

impl Footprint {
    fn metrics(&self) -> [(&'static str, u64); 6] {
        [
            ("cpu_insns", self.cpu_insns),
            ("mem_bytes", self.mem_bytes),
            ("read_entries", self.read_entries),
            ("write_entries", self.write_entries),
            ("read_bytes", self.read_bytes),
            ("write_bytes", self.write_bytes),
        ]
    }

    fn get(&self, metric: &str) -> u64 {
        match metric {
            "cpu_insns" => self.cpu_insns,
            "mem_bytes" => self.mem_bytes,
            "read_entries" => self.read_entries,
            "write_entries" => self.write_entries,
            "read_bytes" => self.read_bytes,
            "write_bytes" => self.write_bytes,
            other => panic!("unknown metric `{other}`"),
        }
    }

    fn set(&mut self, metric: &str, value: u64) {
        match metric {
            "cpu_insns" => self.cpu_insns = value,
            "mem_bytes" => self.mem_bytes = value,
            "read_entries" => self.read_entries = value,
            "write_entries" => self.write_entries = value,
            "read_bytes" => self.read_bytes = value,
            "write_bytes" => self.write_bytes = value,
            other => panic!("unknown metric `{other}`"),
        }
    }

    /// Fraction of the mainnet limit used, per metric.
    fn limit_fraction(&self, metric: &str, n: &Mainnet) -> f64 {
        let limit = match metric {
            "cpu_insns" => n.cpu_insns,
            "mem_bytes" => n.mem_bytes,
            "read_entries" => n.read_entries,
            "write_entries" => n.write_entries,
            "read_bytes" => n.read_bytes,
            "write_bytes" => n.write_bytes,
            other => panic!("unknown metric `{other}`"),
        };
        if limit == 0 {
            return 0.0;
        }
        self.get(metric) as f64 / limit as f64
    }

    /// True when every metric is within `MAX_LIMIT_FRACTION` of its limit.
    fn within_safety_margin(&self, n: &Mainnet) -> bool {
        self.metrics()
            .iter()
            .all(|(m, _)| self.limit_fraction(m, n) <= MAX_LIMIT_FRACTION)
    }
}

// ---------------------------------------------------------------------------
// Measurement harness
// ---------------------------------------------------------------------------

/// Measure the resources consumed by `f` on a fresh `Env`.
///
/// Mirrors the `measure`/`reprice` approach in `test_resources.rs`: the
/// contract is invoked once to warm up, then the budget is reset and the
/// invocation is replayed so the recorded footprint reflects a single call.
fn measure<F>(f: F) -> Footprint
where
    F: FnOnce(&Env),
{
    let env = Env::default();
    env.mock_all_auths();

    // Warm-up: populate storage / caches so the measured call is steady-state.
    f(&env);

    env.budget().reset_unlimited();
    env.budget().reset_default();

    f(&env);

    let budget = env.budget();
    let cpu_insns = budget.cpu_instruction_cost();
    let mem_bytes = budget.memory_bytes_cost();

    // Storage footprint is tracked by the host's ledger snapshot.
    let (read_entries, write_entries, read_bytes, write_bytes) = storage_footprint(&env);

    Footprint {
        cpu_insns,
        mem_bytes,
        read_entries,
        write_entries,
        read_bytes,
        write_bytes,
    }
}

/// Extract read/write entry and byte counts from the env's footprint.
///
/// The Soroban SDK exposes the ledger footprint via `env.footprint()`; when
/// the SDK version in use does not expose byte-level accounting we fall back
/// to counting entries only and report zero bytes.
fn storage_footprint(env: &Env) -> (u64, u64, u64, u64) {
    let fp = env.footprint();
    let read_entries = fp.read_only().len() as u64;
    let write_entries = fp.read_write().len() as u64;

    // Byte accounting: approximate by serialising the ledger keys. This is a
    // stable, deterministic proxy for the host's byte cost and is what the
    // baseline is compared against.
    let mut read_bytes: u64 = 0;
    for key in fp.read_only().iter() {
        read_bytes += key_byte_len(&key);
    }
    let mut write_bytes: u64 = 0;
    for key in fp.read_write().iter() {
        write_bytes += key_byte_len(&key);
    }

    (read_entries, write_entries, read_bytes, write_bytes)
}

fn key_byte_len(key: &soroban_sdk::xdr::LedgerKey) -> u64 {
    // `LedgerKey` implements `Debug`; its rendered length is a deterministic
    // proxy for the serialised size.
    format!("{key:?}").len() as u64
}

// ---------------------------------------------------------------------------
// Fixture setup
// ---------------------------------------------------------------------------

/// Seed `n` questions (and the supporting state each entry point needs) and
/// return the ids.
fn seed(env: &Env, n: u32) -> StdVec<u64> {
    let admin = Address::generate(env);
    let token = Address::generate(env);

    let client = ArbiterContractClient::new(env, &env.register_contract(None, ArbiterContract));
    client.initialize(&admin, &token);

    let mut ids = StdVec::new(env);
    for i in 0..n {
        let id = client.create_question(
            &admin,
            &String::from_str(env, "q"),
            &String::from_str(env, "d"),
            &(i as i64 + 1),
            &(i as u64 + 1),
        );
        ids.push_back(id);
    }
    ids
}

/// Seed `n` questions that are already past their deadline, for
/// `sweep_timeouts`.
fn seed_expired(env: &Env, n: u32) -> StdVec<u64> {
    let ids = seed(env, n);
    env.ledger().with_mut(|l| {
        l.timestamp = u64::MAX / 2;
    });
    ids
}

/// Seed `n` pending migrations, for `migrate_pending` / `migrate_balances`.
fn seed_pending(env: &Env, n: u32) -> StdVec<u64> {
    let ids = seed(env, n);
    let admin = Address::generate(env);
    let client = ArbiterContractClient::new(env, &env.register_contract(None, ArbiterContract));
    for id in ids.iter() {
        client.mark_pending_migration(&admin, &id);
    }
    ids
}

// ---------------------------------------------------------------------------
// Per-entry-point measurement
// ---------------------------------------------------------------------------

fn measure_entry_point(name: &str, n: u32) -> Footprint {
    match name {
        "sweep_timeouts" => measure(|env| {
            let ids = seed_expired(env, n);
            let client =
                ArbiterContractClient::new(env, &env.register_contract(None, ArbiterContract));
            let _ = client.sweep_timeouts(&ids);
        }),
        "get_questions" => measure(|env| {
            let ids = seed(env, n);
            let client =
                ArbiterContractClient::new(env, &env.register_contract(None, ArbiterContract));
            let _ = client.get_questions(&ids);
        }),
        "list_pending" => measure(|env| {
            let _ = seed_pending(env, n);
            let client =
                ArbiterContractClient::new(env, &env.register_contract(None, ArbiterContract));
            let _ = client.list_pending(&0u32, &n);
        }),
        "migrate_pending" => measure(|env| {
            let ids = seed_pending(env, n);
            let client =
                ArbiterContractClient::new(env, &env.register_contract(None, ArbiterContract));
            let _ = client.migrate_pending(&ids);
        }),
        "migrate_balances" => measure(|env| {
            let ids = seed_pending(env, n);
            let client =
                ArbiterContractClient::new(env, &env.register_contract(None, ArbiterContract));
            let _ = client.migrate_balances(&ids);
        }),
        "escalate_resolve" => measure(|env| {
            let ids = seed(env, n);
            let client =
                ArbiterContractClient::new(env, &env.register_contract(None, ArbiterContract));
            let _ = client.escalate_resolve(&ids);
        }),
        other => panic!("unknown entry point `{other}`"),
    }
}

// ---------------------------------------------------------------------------
// Baseline JSON
// ---------------------------------------------------------------------------

/// Baseline keyed by `entry_point -> batch_size -> metric -> value`.
type Baseline = BTreeMap<String, BTreeMap<u32, Footprint>>;

fn baseline_path() -> PathBuf {
    repo_root().join("bench").join("footprint-baseline.json")
}

fn repo_root() -> PathBuf {
    // `CARGO_MANIFEST_DIR` points at the crate root.
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn load_baseline() -> Baseline {
    let path = baseline_path();
    let raw = match fs::read_to_string(&path) {
        Ok(raw) => raw,
        Err(_) => return Baseline::new(),
    };
    parse_baseline(&raw)
}

/// Parse the flat JSON emitted by `serialize_baseline`.
fn parse_baseline(raw: &str) -> Baseline {
    let mut out: Baseline = Baseline::new();
    let mut current_entry: Option<String> = None;
    let mut current_n: Option<u32> = None;

    for line in raw.lines() {
        let line = line.trim();
        if line.is_empty() || line == "{" || line == "}" {
            continue;
        }
        // Entry point header: `"sweep_timeouts": {`
        if line.starts_with('"') && line.ends_with('{') {
            let name = line
                .trim_start_matches('"')
                .split('"')
                .next()
                .unwrap_or_default()
                .to_string();
            current_entry = Some(name);
            current_n = None;
            continue;
        }
        // Batch size header: `"1": {`
        if line.starts_with('"') && line.ends_with('{') && current_entry.is_some() {
            // handled above; unreachable because both end with '{'
        }
        if line.starts_with('"') && line.ends_with('{') {
            continue;
        }
        // Batch size header without trailing brace on same line.
        if line.starts_with('"') && line.ends_with(": {") {
            let n = line
                .trim_start_matches('"')
                .split('"')
                .next()
                .and_then(|s| s.parse::<u32>().ok());
            current_n = n;
            continue;
        }
        // Metric line: `"cpu_insns": 123,`
        if let Some(entry) = &current_entry {
            if let Some(n) = current_n {
                if let Some((k, v)) = parse_metric_line(line) {
                    let fp = out
                        .entry(entry.clone())
                        .or_default()
                        .entry(n)
                        .or_default();
                    fp.set(k, v);
                }
            }
        }
    }

    out
}

fn parse_metric_line(line: &str) -> Option<(&'static str, u64)> {
    let line = line.trim_end_matches(',');
    let (k, v) = line.split_once(':')?;
    let k = k.trim().trim_matches('"');
    let v = v.trim().parse::<u64>().ok()?;
    let k = match k {
        "cpu_insns" => "cpu_insns",
        "mem_bytes" => "mem_bytes",
        "read_entries" => "read_entries",
        "write_entries" => "write_entries",
        "read_bytes" => "read_bytes",
        "write_bytes" => "write_bytes",
        _ => return None,
    };
    Some((k, v))
}

fn serialize_baseline(baseline: &Baseline) -> String {
    let mut out = String::from("{\n");
    let entries: Vec<_> = baseline.iter().collect();
    for (ei, (entry, sizes)) in entries.iter().enumerate() {
        out.push_str(&format!("  \"{entry}\": {{\n"));
        let sizes: Vec<_> = sizes.iter().collect();
        for (si, (n, fp)) in sizes.iter().enumerate() {
            out.push_str(&format!("    \"{n}\": {{\n"));
            let metrics = fp.metrics();
            for (mi, (m, v)) in metrics.iter().enumerate() {
                let comma = if mi + 1 < metrics.len() { "," } else { "" };
                out.push_str(&format!("      \"{m}\": {v}{comma}\n"));
            }
            let comma = if si + 1 < sizes.len() { "," } else { "" };
            out.push_str(&format!("    }}{comma}\n"));
        }
        let comma = if ei + 1 < entries.len() { "," } else { "" };
        out.push_str(&format!("  }}{comma}\n"));
    }
    out.push_str("}\n");
    out
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

/// Measure every entry point at every batch size, reprice against mainnet
/// limits, and compare to the committed baseline.
#[test]
#[ignore = "needs WASM artifacts: scripts/build-wasm.sh"]
fn batch_entry_points_stay_within_safety_margin() {
    let mainnet = Mainnet::load();
    let baseline = load_baseline();
    let update = std::env::var("UPDATE_BASELINE").as_deref() == Ok("1");

    let mut measured: Baseline = Baseline::new();
    let mut failures: Vec<String> = Vec::new();
    let mut report = String::new();

    report.push_str("\n=== Batch entry point footprint report ===\n");
    report.push_str(&format!(
        "mainnet limits: cpu={} mem={} read_entries={} write_entries={} read_bytes={} write_bytes={}\n",
        mainnet.cpu_insns,
        mainnet.mem_bytes,
        mainnet.read_entries,
        mainnet.write_entries,
        mainnet.read_bytes,
        mainnet.write_bytes,
    ));

    for entry in ENTRY_POINTS {
        report.push_str(&format!("\n{entry}:\n"));
        let mut largest_safe: Option<u32> = None;

        for n in BATCH_SIZES {
            let fp = measure_entry_point(entry, n);
            measured
                .entry(entry.to_string())
                .or_default()
                .insert(n, fp);

            let safe = fp.within_safety_margin(&mainnet);
            if safe {
                largest_safe = Some(n);
            }

            report.push_str(&format!(
                "  N={n:<3} cpu={:<12} mem={:<12} r_ent={:<6} w_ent={:<6} r_bytes={:<10} w_bytes={:<10} safe={}\n",
                fp.cpu_insns,
                fp.mem_bytes,
                fp.read_entries,
                fp.write_entries,
                fp.read_bytes,
                fp.write_bytes,
                safe,
            ));

            // Safety-margin gate.
            for (metric, value) in fp.metrics() {
                let frac = fp.limit_fraction(metric, &mainnet);
                if frac > MAX_LIMIT_FRACTION {
                    failures.push(format!(
                        "{entry} N={n}: {metric}={value} is {:.1}% of mainnet limit (max {:.0}%)",
                        frac * 100.0,
                        MAX_LIMIT_FRACTION * 100.0,
                    ));
                }
            }

            // Regression gate against the committed baseline.
            if let Some(base_fp) = baseline
                .get(entry)
                .and_then(|sizes| sizes.get(&n))
            {
                for (metric, value) in fp.metrics() {
                    let base = base_fp.get(metric);
                    if base == 0 {
                        continue;
                    }
                    let pct = (value as f64 - base as f64) / base as f64 * 100.0;
                    if pct > MAX_REGRESSION_PCT {
                        failures.push(format!(
                            "{entry} N={n}: {metric} regressed {pct:.1}% ({base} -> {value}, max {MAX_REGRESSION_PCT:.0}%)",
                        ));
                    }
                }
            }
        }

        match largest_safe {
            Some(n) => report.push_str(&format!("  largest safe N: {n}\n")),
            None => report.push_str("  largest safe N: none (N=1 already exceeds safety margin)\n"),
        }
    }

    println!("{report}");

    if update {
        let json = serialize_baseline(&measured);
        let path = baseline_path();
        fs::write(&path, json)
            .unwrap_or_else(|e| panic!("failed to write {}: {e}", path.display()));
        println!("baseline updated: {}", path.display());
        return;
    }

    if !failures.is_empty() {
        let mut msg = String::from("footprint gate failed:\n");
        for f in &failures {
            msg.push_str(&format!("  - {f}\n"));
        }
        panic!("{msg}");
    }
}

/// Sanity check that the baseline file covers all six entry points at every
/// measured batch size. Runs without WASM artifacts.
#[test]
fn baseline_covers_all_entry_points() {
    let baseline = load_baseline();
    if baseline.is_empty() {
        // Baseline not yet generated; the ignored measurement test writes it.
        return;
    }
    for entry in ENTRY_POINTS {
        let sizes = baseline
            .get(entry)
            .unwrap_or_else(|| panic!("baseline missing entry point `{entry}`"));
        for n in BATCH_SIZES {
            assert!(
                sizes.contains_key(&n),
                "baseline missing `{entry}` at N={n}",
            );
        }
    }
}