//! End-to-end tests of the referee run loop against a fake Criterion bench
//! (`tests/fixtures/fake_bench.sh`), through the real `taskset … perf stat …` wrapper.
//! Every test uses its own temporary ledger, lock and scratch; none touches the real ledger.

use r3_referee::host::{Probe, SIBLING_OFFSET};
use r3_referee::ledger;
use r3_referee::run::{manifest_path, null_band, run, RunEnv, RunKind, RunSpec, DATASETS_ROOT};
use r3_referee::verdicts::Band;
use r3_referee::session::{sha256_file, Arm};
use serde_json::{json, Value};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const REAL_LEDGER: &str = "/home/dev/projects/machsmith/round3/results/ledger.jsonl";

fn tmpdir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("r3-run-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn fake_bench() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake_bench.sh")
}

/// A wrapper script that sets `vars` and execs the fake bench; it is one arm's "binary".
fn arm(dir: &Path, file: &str, name: &str, vars: &[(&str, &str)]) -> Arm {
    let mut s = String::from("#!/bin/sh\n");
    for (k, v) in vars {
        s.push_str(&format!("export {k}='{v}'\n"));
    }
    s.push_str(&format!("exec '{}' \"$@\"\n", fake_bench().display()));
    let p = dir.join(file);
    std::fs::write(&p, s).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    Arm { name: name.into(), bin: p.clone(), sha256: sha256_file(&p).unwrap() }
}

/// An always-quiet probe (like test mode's `QuietProbe`) that also steers `choose_core` to `core`
/// (it and its SMT sibling idle, every other CPU busy), so the record's core can be checked.
/// With `foreign` set, the chosen core also reports busy time (after the two `choose_core`
/// snapshots) that no bench arm used, so the foreign-CPU rule fires.
struct CoreProbe {
    core: usize,
    calls: AtomicU64,
    foreign: bool,
}

impl Probe for CoreProbe {
    fn loadavg(&self) -> (f64, f64, f64) {
        (0.0, 0.0, 0.0)
    }
    fn cargo_rustc_pids(&self) -> Vec<u32> {
        Vec::new()
    }
    fn cpu_times(&self) -> BTreeMap<usize, (u64, u64)> {
        let k = self.calls.fetch_add(1, Ordering::SeqCst);
        let n = k * 100;
        (0..32)
            .map(|c| {
                let busy = if c == self.core && self.foreign && k >= 2 {
                    n
                } else if c == self.core || c == self.core + SIBLING_OFFSET {
                    0
                } else {
                    n
                };
                (c, (busy, n))
            })
            .collect()
    }
}

fn env_in(dir: &Path, core: usize) -> RunEnv {
    RunEnv {
        ledger: dir.join("ledger.jsonl"),
        lock: dir.join("r3.lock"),
        scratch: dir.join("scratch"),
        probe: Arc::new(CoreProbe { core, calls: AtomicU64::new(0), foreign: false }),
        quiet: false,
        test_mode: true,
        bench_env: cqlite_env(),
        base_commit: None,
        case_filter: None,
        bench_cwd: None,
    }
}

/// The `env` of `cqlite` in round3/codebases.json.
fn cqlite_env() -> BTreeMap<String, String> {
    BTreeMap::from([("CQLITE_DATASETS_ROOT".to_string(), DATASETS_ROOT.to_string())])
}

const COMMIT: &str = "7f9abe3663254724439dbe71aff77bb93faa1c2d";

/// Writes `<bin>.meta.json` as round3/build.sh would; `sha` overrides the true sha256.
fn write_manifest(a: &Arm, sha: Option<&str>) {
    write_manifest_for(a, sha, json!("cqlite"), json!(COMMIT));
}

fn write_manifest_for(a: &Arm, sha: Option<&str>, codebase: Value, commit: Value) {
    write_manifest_bench(a, sha, codebase, commit, "read");
}

fn write_manifest_bench(a: &Arm, sha: Option<&str>, codebase: Value, commit: Value, bench: &str) {
    let m = json!({
        "codebase": codebase, "commit": commit, "branch": null, "bench": bench, "package": "p",
        "features": "", "sha256": sha.unwrap_or(&a.sha256), "built_at": "2026-11-13T00:00:00Z",
    });
    std::fs::write(manifest_path(&a.bin), m.to_string()).unwrap();
}

/// A non-test-mode environment (still a temp ledger, no quiet wait) whose codebase has `COMMIT`
/// as its base commit, the commit `write_manifest` stamps.
fn real_env_in(dir: &Path, core: usize) -> RunEnv {
    RunEnv { test_mode: false, base_commit: Some(COMMIT.into()), ..env_in(dir, core) }
}

fn spec(kind: RunKind, base: &Arm, cand: &Arm, sessions: u32, targets: &[&str], null_ref: Option<&str>) -> RunSpec {
    RunSpec {
        kind,
        codebase: "cqlite".into(),
        workload: "read".into(),
        base: base.clone(),
        cand: cand.clone(),
        sessions: Some(sessions),
        targets: targets.iter().map(|s| s.to_string()).collect(),
        rule: None,
        null_ref: null_ref.map(String::from),
    }
}

fn record(env: &RunEnv, id: &str) -> Value {
    ledger::read_all(&env.ledger).unwrap().into_iter().find(|r| r["id"] == id).expect("record")
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()
}

/// A null record (40 tight sessions on g/a, g/b) for `base_sha`. `age_days` = None appends it
/// normally; Some(d) writes it as the first ledger line with `at` d days ago.
fn synthetic_null(env: &RunEnv, base_sha: &str, age_days: Option<u64>) -> String {
    let body = null_body(base_sha, 40, &["g/a", "g/b"], 0.0002, 0.0002);
    match age_days {
        None => ledger::append(&env.ledger, "null", body).unwrap(),
        Some(d) => {
            let mut rec = body.as_object().unwrap().clone();
            rec.insert("id".into(), json!("R3-000001"));
            rec.insert("kind".into(), json!("null"));
            rec.insert("at".into(), json!(ledger::iso_utc(now() - d * 86_400)));
            std::fs::write(&env.ledger, format!("{}\n", Value::Object(rec))).unwrap();
            "R3-000001".into()
        }
    }
}

/// The body of a null record with `n` valid sessions over `cases`. Session i's ratios are
/// 1 +- k * spread (alternating by case), where spread is `early` for the first 20 sessions and
/// `late` after them, so a band over the first 20 differs from a band over all of them. One
/// rejected session with a wild ratio comes first: "first 20 valid" must skip it.
fn null_body(base_sha: &str, n: usize, cases: &[&str], early: f64, late: f64) -> Value {
    let mut sessions = vec![json!({"rejection": {"Load": 9.0}, "cases": cases.iter().map(|c| (c.to_string(), json!({"ratio": 3.0}))).collect::<serde_json::Map<_, _>>()})];
    for i in 0..n {
        let spread = if i < 20 { early } else { late };
        // a drift within each half, so the set mean is not 1.0 and the band is not zero
        let j = 1.0 + (i % 20) as f64 * spread;
        let m: serde_json::Map<String, Value> =
            cases.iter().enumerate().map(|(k, c)| (c.to_string(), json!({"ratio": if k % 2 == 0 { j } else { j * j }}))).collect();
        sessions.push(json!({"rejection": null, "cases": m}));
    }
    json!({
        "status": "OK", "codebase": "cqlite", "workload": "read", "test_mode": true,
        "base": {"sha256": base_sha}, "cand": {"sha256": base_sha},
        "cases": cases, "sessions": sessions,
    })
}

fn append_null(env: &RunEnv, body: Value) -> String {
    ledger::append(&env.ledger, "null", body).unwrap()
}

/// Fake-bench settings for runs of many sessions: no sleep.
const FAST: [(&str, &str); 1] = [("FAKE_SLEEP", "0")];

fn valid_sessions(r: &Value) -> usize {
    r["sessions"].as_array().unwrap().iter().filter(|s| s["rejection"].is_null()).count()
}

#[test]
fn null_on_identical_is_tied() {
    let d = tmpdir("null");
    let (b, c) = (arm(&d, "a.sh", "base", &FAST), arm(&d, "b.sh", "cand", &FAST));
    assert_eq!(b.sha256, c.sha256);
    let env = env_in(&d, 2);
    // no --sessions: a null runs the protocol's 40 (D3-4)
    let id = run(&RunSpec { sessions: None, ..spec(RunKind::Null, &b, &c, 0, &[], None) }, &env).unwrap();
    let r = record(&env, &id);
    assert_eq!(r["kind"], "null");
    assert_eq!(r["status"], "OK", "{r}");
    assert_eq!(r["test_mode"], true);
    assert_eq!(r["core"], 2);
    assert!(r["base"]["rev"].is_null() && r["cand"]["rev"].is_null());
    assert_eq!(r["datasets_root"], DATASETS_ROOT);
    assert_eq!(r["codebase"], "cqlite");
    assert_eq!(r["bench_env"], json!({"CQLITE_DATASETS_ROOT": DATASETS_ROOT}));
    assert_eq!(r["sessions_completed"], 40);
    assert_eq!(valid_sessions(&r), 40);
    assert_eq!((&r["sessions_requested"], &r["sessions_protocol"], &r["protocol_deviation"]), (&json!(40), &json!(40), &json!(false)));
    assert_eq!(r["target_cases"], 2, "a null's target set is its whole workload");
    assert!(r["b_workload_first20"].as_f64().unwrap() < 0.01, "{}", r["b_workload_first20"]);
    for k in ["null_sessions_used", "verdict", "T"] {
        assert!(r.get(k).is_none(), "{k} in a null record");
    }
    assert_eq!(r["band_sessions"], 40, "a null's own b_workload is over all its valid sessions");
    let w = &r["intervals"]["workload"];
    assert!(w["lo"].as_f64().unwrap() <= 1.0 && w["hi"].as_f64().unwrap() >= 1.0, "{w}");
    assert!(r["b_workload"].as_f64().unwrap() < 0.01, "{}", r["b_workload"]);
    assert!(r["intervals"]["cases"]["g/a"]["point"].is_number());
    // per-session per-case ratios are stored so nullband can recompute any target set
    let s0 = &r["sessions"][0];
    assert!(s0["cases"]["g/b"]["ratio"].is_number() && s0["cases"]["g/b"]["base_ns"].is_number());
    assert!(s0["perf"].is_object() && s0["order"].as_array().unwrap().len() == 2);
    let Band { b_targets, b_workload, sessions_used, .. } = null_band(&r, "read", &["g/a".to_string()], 40).unwrap();
    assert!(b_targets.unwrap() < 0.01 && b_workload < 0.01);
    assert_eq!(sessions_used, 40);
}

#[test]
fn slow_arm_loses() {
    let d = tmpdir("slow");
    let b = arm(&d, "a.sh", "base", &FAST);
    let c = arm(&d, "b.sh", "cand", &[FAST[0], ("FAKE_FACTOR", "1.2")]);
    let env = env_in(&d, 3);
    let null = synthetic_null(&env, &b.sha256, None);
    // at the protocol's count (40 for a 2-case workload): only then is there a verdict (D3-13)
    let id = run(&RunSpec { sessions: None, ..spec(RunKind::Calibration, &b, &c, 0, &[], Some(&null)) }, &env).unwrap();
    let r = record(&env, &id);
    assert_eq!(r["status"], "OK", "{r}");
    assert_eq!(r["verdicts"]["workload"]["verdict"], "LOST");
    assert_eq!(r["verdict"], "LOST");
    assert_eq!(r["T"], 0.05);
}

#[test]
fn fast_arm_wins_on_targets() {
    let d = tmpdir("fast");
    let b = arm(&d, "a.sh", "base", &FAST);
    let b2 = arm(&d, "a2.sh", "base", &FAST);
    let c = arm(&d, "b.sh", "cand", &[FAST[0], ("FAKE_FACTOR", "0.8"), ("FAKE_FACTOR_CASES", "g/a")]);
    let env = env_in(&d, 4);
    // a real null run feeds the confirmation
    let null = run(&spec(RunKind::Null, &b, &b2, 40, &[], None), &env).unwrap();
    let id = run(&spec(RunKind::Confirm, &b, &c, 40, &["g/a"], Some(&null)), &env).unwrap();
    let r = record(&env, &id);
    assert_eq!(r["status"], "OK", "{r}");
    assert_eq!(r["verdicts"]["targets"]["verdict"], "WON");
    assert_eq!(r["verdict"], "WON");
    let wp = r["verdicts"]["workload"]["interval"]["point"].as_f64().unwrap();
    assert!((wp - 0.8f64.sqrt()).abs() < 0.01, "workload point {wp}");
    assert!(r["b_targets"].is_number() && r["b_workload"].is_number());
    assert_eq!((&r["target_cases"], &r["sessions_protocol"], &r["band_sessions"]), (&json!(1), &json!(40), &json!(40)));
    assert_eq!(r["protocol_deviation"], false);
    assert!(r.get("null_sessions_used").is_none(), "one name for the count: band_sessions");
    assert_eq!(r["null_ref"], null.as_str());
    assert!(r.get("provisional").is_none());
}

#[test]
fn missing_case_rejects() {
    let d = tmpdir("missing");
    let b = arm(&d, "a.sh", "base", &[]);
    let c = arm(&d, "b.sh", "cand", &[("FAKE_CASES", "g/a")]);
    let env = env_in(&d, 6);
    let null = synthetic_null(&env, &b.sha256, None);
    let id = run(&spec(RunKind::Calibration, &b, &c, 5, &[], Some(&null)), &env).unwrap();
    let r = record(&env, &id);
    assert_eq!(r["status"], "NOISE_GATE_FAILED", "{r}");
    let s = r["sessions"].as_array().unwrap();
    assert_eq!(s.len(), 4);
    for x in s {
        assert_eq!(x["rejection"], json!({"MissingCase": "g/b"}), "{x}");
    }
    assert!(r.get("verdict").map_or(true, |v| v.is_null()));
}

#[test]
fn process_failure_rejects() {
    let d = tmpdir("fail");
    let b = arm(&d, "a.sh", "base", &[]);
    let c = arm(&d, "b.sh", "cand", &[("FAKE_EXIT", "3")]);
    let env = env_in(&d, 7);
    let null = synthetic_null(&env, &b.sha256, None);
    let id = run(&spec(RunKind::Calibration, &b, &c, 5, &[], Some(&null)), &env).unwrap();
    let r = record(&env, &id);
    assert_eq!(r["status"], "NOISE_GATE_FAILED", "{r}");
    let s = r["sessions"].as_array().unwrap();
    assert_eq!(s.len(), 4);
    for x in s {
        let msg = x["rejection"]["ProcessFailed"].as_str().unwrap_or_else(|| panic!("{x}"));
        assert!(msg.contains("failing with exit 3"), "{msg}");
    }
    assert_eq!(r["sessions_completed"], 0);
}

#[test]
fn foreign_cpu_gate_rejects() {
    let d = tmpdir("foreign");
    let b = arm(&d, "a.sh", "base", &[]);
    let c = arm(&d, "b.sh", "cand", &[("FAKE_FACTOR", "0.9")]);
    let mut env = env_in(&d, 11);
    env.probe = Arc::new(CoreProbe { core: 11, calls: AtomicU64::new(0), foreign: true });
    let null = synthetic_null(&env, &b.sha256, None);
    let id = run(&spec(RunKind::Screen, &b, &c, 2, &[], Some(&null)), &env).unwrap();
    let r = record(&env, &id);
    assert_eq!(r["status"], "NOISE_GATE_FAILED", "{r}");
    for s in r["sessions"].as_array().unwrap() {
        assert!(s["rejection"]["ForeignCpu"].as_f64().unwrap() > 0.02, "{s}");
        let p = &s["procs"]["base"];
        assert!(p["foreign_frac"].as_f64().unwrap() > 0.02, "{p}");
        assert!(p["core_busy_s"].as_f64().is_some() && p["own_cpu_s"].as_f64().is_some(), "{p}");
    }
}

#[test]
fn same_sha_refused() {
    let d = tmpdir("same");
    let (b, c) = (arm(&d, "a.sh", "base", &[]), arm(&d, "b.sh", "cand", &[]));
    let env = env_in(&d, 8);
    let null = synthetic_null(&env, &b.sha256, None);
    let id = run(&spec(RunKind::Confirm, &b, &c, 5, &[], Some(&null)), &env).unwrap();
    let r = record(&env, &id);
    assert_eq!(r["status"], "refused");
    assert_eq!(r["sessions"].as_array().unwrap().len(), 0);
    assert!(r["reason"].as_str().unwrap().contains("sha256"), "{r}");
    assert!(!env.scratch.join("s0").exists(), "no session may run");
}

#[test]
fn stale_null_refused() {
    let d = tmpdir("stale");
    let b = arm(&d, "a.sh", "base", &[]);
    let c = arm(&d, "b.sh", "cand", &[("FAKE_FACTOR", "0.9")]);
    let env = env_in(&d, 8);
    let null = synthetic_null(&env, &b.sha256, Some(8));
    let id = run(&spec(RunKind::Confirm, &b, &c, 5, &[], Some(&null)), &env).unwrap();
    let r = record(&env, &id);
    assert_eq!(r["status"], "refused", "{r}");
    assert!(r["reason"].as_str().unwrap().contains("days"), "{r}");
    assert_eq!(r["sessions"].as_array().unwrap().len(), 0);
}

#[test]
fn null_on_other_base_refused() {
    let d = tmpdir("otherbase");
    let b = arm(&d, "a.sh", "base", &[]);
    let c = arm(&d, "b.sh", "cand", &[("FAKE_FACTOR", "0.9")]);
    let env = env_in(&d, 8);
    let null = synthetic_null(&env, "0000", None);
    let id = run(&spec(RunKind::Screen, &b, &c, 5, &[], Some(&null)), &env).unwrap();
    assert_eq!(record(&env, &id)["status"], "refused");
    let id = run(&spec(RunKind::Screen, &b, &c, 5, &[], None), &env).unwrap();
    assert_eq!(record(&env, &id)["status"], "refused");
}

#[test]
fn regression_flagged() {
    let d = tmpdir("regr");
    let b = arm(&d, "a.sh", "base", &[]);
    let c = arm(&d, "b.sh", "cand", &[("FAKE_FACTOR", "1.3"), ("FAKE_FACTOR_CASES", "g/b")]);
    let env = env_in(&d, 9);
    let null = synthetic_null(&env, &b.sha256, None);
    let id = run(&spec(RunKind::Crosscheck, &b, &c, 5, &[], Some(&null)), &env).unwrap();
    let r = record(&env, &id);
    assert_eq!(r["status"], "OK", "{r}");
    assert_eq!(r["results"]["g/b"]["REGRESSION"], true);
    assert_eq!(r["results"]["g/b"]["perf_gate_10pct"], true);
    assert_eq!(r["results"]["g/a"]["REGRESSION"], false);
    assert_eq!(r["results"]["g/a"]["perf_gate_10pct"], false);
    assert!(r.get("verdict").is_none() && r.get("verdicts").is_none(), "a cross-check issues no verdict: {r}");
    assert!(r["workload_interval"]["lo"].is_number());
    let out = Command::new(env!("CARGO_BIN_EXE_r3"))
        .args(["report", &id])
        .env("R3_LEDGER", &env.ledger)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let md = String::from_utf8_lossy(&out.stdout);
    assert!(md.contains("crosscheck") && md.contains("g/b") && md.contains("REGRESSION"), "{md}");
    assert!(md.contains("protocol deviation"), "{md}");
}

#[test]
fn screen_is_provisional() {
    let d = tmpdir("screen");
    let b = arm(&d, "a.sh", "base", &[]);
    let c = arm(&d, "b.sh", "cand", &[("FAKE_FACTOR", "0.98")]);
    let env = env_in(&d, 10);
    let null = synthetic_null(&env, &b.sha256, None);
    let id = run(&spec(RunKind::Screen, &b, &c, 3, &[], Some(&null)), &env).unwrap();
    let r = record(&env, &id);
    assert_eq!(r["provisional"], true);
    assert_eq!(r["kind"], "screen");
}

#[test]
fn nullband_rejects_wrong_workload() {
    let d = tmpdir("nb");
    let env = env_in(&d, 8);
    let id = synthetic_null(&env, "ab", None);
    let r = record(&env, &id);
    assert!(null_band(&r, "decode", &[], 40).is_err());
    assert!(null_band(&r, "read", &["g/zzz".to_string()], 40).is_err());
    let b = null_band(&r, "read", &[], 40).unwrap();
    assert!(b.b_targets.is_none() && b.b_workload < 0.01);
    assert_eq!((b.target_cases, b.sessions_used, b.sessions_valid), (2, 40, 40), "no targets = the whole workload");
}

fn cli_env(cmd: &mut Command, d: &Path) {
    cmd.env("R3_TEST_MODE", "1")
        .env("R3_LEDGER", d.join("ledger.jsonl"))
        .env("R3_LOCK", d.join("r3.lock"))
        .env("R3_SCRATCH", d.join("scratch"));
}

#[test]
fn abort_records() {
    let d = tmpdir("abort");
    let b = arm(&d, "a.sh", "base", &[("FAKE_SLEEP", "1")]);
    let c = arm(&d, "b.sh", "cand", &[("FAKE_SLEEP", "1")]);
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_r3"));
    cmd.args(["run", "--kind", "null", "--codebase", "cqlite", "--workload", "read", "--sessions", "20", "--base"])
        .arg(&b.bin)
        .arg("--cand")
        .arg(&c.bin);
    cli_env(&mut cmd, &d);
    let mut child = cmd.spawn().unwrap();
    let t = Instant::now();
    // progress.json is rewritten after every session
    let completed = || -> u64 {
        std::fs::read_to_string(d.join("scratch/progress.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|v| v["sessions_completed"].as_u64())
            .unwrap_or(0)
    };
    while completed() < 1 {
        assert!(t.elapsed() < Duration::from_secs(60), "first session never completed");
        assert!(child.try_wait().unwrap().is_none(), "r3 exited early");
        std::thread::sleep(Duration::from_millis(50));
    }
    unsafe { libc::kill(child.id() as i32, libc::SIGTERM) };
    let st = child.wait().unwrap();
    assert!(!st.success());
    assert!(t.elapsed() < Duration::from_secs(30));
    let recs = ledger::read_all(&d.join("ledger.jsonl")).unwrap();
    let last = recs.last().expect("an aborted record");
    assert_eq!(last["status"], "aborted", "{last}");
    assert!(last["sessions_completed"].as_u64().unwrap() >= 1);
    assert_eq!(last["test_mode"], true);
    let free = Command::new("flock").arg("-n").arg(d.join("r3.lock")).arg("true").status().unwrap();
    assert!(free.success(), "lock still held");
}

#[test]
fn test_mode_refuses_real_ledger() {
    let before = std::fs::read(REAL_LEDGER).ok();
    let d = tmpdir("real");
    let (b, c) = (arm(&d, "a.sh", "base", &[]), arm(&d, "b.sh", "cand", &[]));
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_r3"));
    cmd.args(["run", "--kind", "null", "--codebase", "cqlite", "--workload", "read", "--sessions", "1", "--base"])
        .arg(&b.bin)
        .arg("--cand")
        .arg(&c.bin);
    cli_env(&mut cmd, &d);
    cmd.env("R3_LEDGER", REAL_LEDGER);
    let out = cmd.output().unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("test mode"), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(std::fs::read(REAL_LEDGER).ok(), before, "the real ledger changed");
    assert!(!d.join("scratch").exists());
}

#[test]
fn cli_nullband_prints_t() {
    let d = tmpdir("clinb");
    let env = env_in(&d, 8);
    let id = synthetic_null(&env, "ab", None);
    let tf = d.join("targets.json");
    std::fs::write(&tf, r#"["g/a"]"#).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_r3"))
        .args(["nullband", "--null", &id, "--codebase", "cqlite", "--workload", "read", "--targets"])
        .arg(&tf)
        .env("R3_LEDGER", &env.ledger)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    // both bands of the target set (D3-13), each with its own T
    for n in ["20", "40"] {
        let b = &v["bands"][n];
        assert!(b["b_targets"].is_number() && b["b_workload"].is_number(), "{n}: {v}");
        assert_eq!(b["T"], 0.05, "{n}");
    }
    assert_eq!((&v["target_cases"], &v["null_sessions_valid"]), (&json!(1), &json!(40)));
    // and which one each run kind uses for this 1-case target set
    assert_eq!(v["band_sessions"], json!({"confirm": 40, "calibration": 40, "screen": 40, "proposal": 20, "crosscheck": 20}));
    assert!(v.get("b_targets").is_none() && v.get("T").is_none(), "no unlabelled band: {v}");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("1 target case") && err.contains("confirm, calibration and screen use the first 40") && err.contains("proposal and crosscheck use the first 20"), "{err}");
}

#[test]
fn manifest_mismatch_refused_outside_test_mode() {
    let d = tmpdir("manifest");
    let b = arm(&d, "a.sh", "base", &[]);
    let c = arm(&d, "b.sh", "cand", &[("FAKE_FACTOR", "0.9")]);
    let env = real_env_in(&d, 8);
    // missing manifests
    let id = run(&spec(RunKind::Screen, &b, &c, 2, &[], Some("R3-000099")), &env).unwrap();
    let r = record(&env, &id);
    assert_eq!(r["status"], "refused");
    assert!(r["reason"].as_str().unwrap().contains("manifest"), "{r}");
    assert!(r.get("test_mode").is_none());
    // cand manifest names another binary
    write_manifest(&b, None);
    write_manifest(&c, Some("00ff"));
    let id = run(&spec(RunKind::Screen, &b, &c, 2, &[], Some("R3-000099")), &env).unwrap();
    let r = record(&env, &id);
    assert_eq!(r["status"], "refused");
    let reason = r["reason"].as_str().unwrap();
    assert!(reason.contains("manifest") && reason.contains("00ff"), "{reason}");
    assert!(!env.scratch.join("s0").exists());
}

#[test]
fn manifest_recorded() {
    let d = tmpdir("manifestok");
    let (b, c) = (arm(&d, "a.sh", "base", &[]), arm(&d, "b.sh", "cand", &[]));
    write_manifest(&b, None);
    write_manifest(&c, None);
    let env = env_in(&d, 12);
    let id = run(&spec(RunKind::Null, &b, &c, 1, &[], None), &env).unwrap();
    let r = record(&env, &id);
    assert_eq!(r["status"], "OK", "{r}");
    assert_eq!(r["base"]["rev"]["commit"], COMMIT);
    assert_eq!(r["base"]["rev"]["codebase"], "cqlite");
    assert!(r["base"]["rev"].get("cqlite_commit").is_none());
    assert_eq!(r["cand"]["rev"]["sha256"], c.sha256.as_str());
}

#[test]
fn datasets_root_required_outside_test_mode() {
    let d = tmpdir("datasets");
    let b = arm(&d, "a.sh", "base", &[]);
    let c = arm(&d, "b.sh", "cand", &[("FAKE_FACTOR", "0.9")]);
    write_manifest(&b, None);
    write_manifest(&c, None);
    for root in [None, Some("/tmp/elsewhere")] {
        let bench_env = root.map(|r| ("CQLITE_DATASETS_ROOT".to_string(), r.to_string())).into_iter().collect();
        let env = RunEnv { bench_env, ..real_env_in(&d, 8) };
        let id = run(&spec(RunKind::Screen, &b, &c, 2, &[], Some("R3-000099")), &env).unwrap();
        let r = record(&env, &id);
        assert_eq!(r["status"], "refused");
        assert!(r["reason"].as_str().unwrap().contains("CQLITE_DATASETS_ROOT"), "{r}");
    }
}

/// The datasets-root refusal is CQLite's alone: another codebase runs with whatever its
/// configuration gives, here nothing, and is refused only later (no such null).
#[test]
fn datasets_root_not_required_for_other_codebases() {
    let d = tmpdir("datasets-arrow");
    let b = arm(&d, "a.sh", "base", &[]);
    let c = arm(&d, "b.sh", "cand", &[("FAKE_FACTOR", "0.9")]);
    for a in [&b, &c] {
        write_manifest_bench(a, None, json!("arrow-rs"), json!(COMMIT), "metadata");
    }
    let env = RunEnv { bench_env: BTreeMap::new(), ..real_env_in(&d, 8) };
    let s = RunSpec { codebase: "arrow-rs".into(), workload: "metadata".into(), ..spec(RunKind::Screen, &b, &c, 2, &[], Some("R3-000099")) };
    let r = record(&env, &run(&s, &env).unwrap());
    assert_eq!(r["status"], "refused");
    let reason = r["reason"].as_str().unwrap();
    assert!(!reason.contains("CQLITE_DATASETS_ROOT") && reason.contains("R3-000099"), "{reason}");
    assert_eq!(r["datasets_root"], Value::Null);
    assert_eq!(r["bench_env"], json!({}));
}

fn envdump(env: &RunEnv, session: u32, role: &str) -> BTreeMap<String, String> {
    let text = std::fs::read_to_string(env.scratch.join(format!("s{session}/{role}.envdump"))).unwrap();
    text.lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

/// A bench process gets exactly the configured variables: this test process has
/// CQLITE_DATASETS_ROOT in its own environment, and an arrow-rs bench must not inherit it.
#[test]
fn bench_env_is_exactly_the_configured_one() {
    let d = tmpdir("benchenv");
    let (b, c) = (arm(&d, "a.sh", "base", &[("FAKE_ENVDUMP", "1")]), arm(&d, "b.sh", "cand", &[("FAKE_ENVDUMP", "1")]));
    let null = |codebase: &str| RunSpec { codebase: codebase.into(), ..spec(RunKind::Null, &b, &c, 1, &[], None) };
    std::env::set_var("CQLITE_DATASETS_ROOT", "/from/the/parent/process");
    // a non-probe run must not pass a probe file name on, even one the parent process has
    std::env::set_var("R3_PROBE_OUT", "/from/the/parent/process.json");

    let env = RunEnv { bench_env: BTreeMap::from([("FAKE_CFG".to_string(), "from-config".to_string())]), scratch: d.join("arrow"), ..env_in(&d, 5) };
    let r = record(&env, &run(&null("arrow-rs"), &env).unwrap());
    assert_eq!(r["status"], "OK", "{r}");
    assert_eq!((&r["codebase"], &r["bench_env"], &r["datasets_root"]), (&json!("arrow-rs"), &json!({"FAKE_CFG": "from-config"}), &Value::Null));
    for role in ["base", "cand"] {
        let e = envdump(&env, 0, role);
        assert_eq!((e["CQLITE_DATASETS_ROOT"].as_str(), e["FAKE_CFG"].as_str()), ("<unset>", "from-config"), "{role}");
        assert_eq!(e["R3_PROBE_OUT"], "<unset>", "only a probe run names a probe file");
    }

    let env = RunEnv { scratch: d.join("cqlite"), ..env_in(&d, 5) };
    let r = record(&env, &run(&null("cqlite"), &env).unwrap());
    assert_eq!(r["status"], "OK", "{r}");
    assert_eq!(envdump(&env, 0, "base")["CQLITE_DATASETS_ROOT"], DATASETS_ROOT, "the configured value, not the parent's");
}

#[test]
fn null_case_set_mismatch_issues_no_verdict() {
    let d = tmpdir("nullmis");
    let b = arm(&d, "a.sh", "base", &[("FAKE_CASES", "g/a,g/b,g/c")]);
    let c = arm(&d, "b.sh", "cand", &[("FAKE_CASES", "g/a,g/b,g/c"), ("FAKE_FACTOR", "0.8")]);
    let env = env_in(&d, 13);
    let null = synthetic_null(&env, &b.sha256, None); // cases g/a, g/b
    let id = run(&spec(RunKind::Confirm, &b, &c, 2, &[], Some(&null)), &env).unwrap();
    let r = record(&env, &id);
    assert_eq!(r["status"], "NULL_MISMATCH", "{r}");
    assert!(r["reason"].as_str().unwrap().contains("null case set differs"));
    assert_eq!(r["null_cases_match"], false);
    for k in ["verdict", "verdicts", "results", "T"] {
        assert!(r.get(k).is_none(), "{k} present: {r}");
    }
    assert_eq!(valid_sessions(&r), 2);
    let out = Command::new(env!("CARGO_BIN_EXE_r3")).args(["report", &id]).env("R3_LEDGER", &env.ledger).output().unwrap();
    assert!(String::from_utf8_lossy(&out.stdout).contains("null case set differs"));
}

#[test]
fn zero_median_rejects_session() {
    let d = tmpdir("zero");
    let b = arm(&d, "a.sh", "base", &[]);
    let c = arm(&d, "b.sh", "cand", &[("FAKE_ZERO_CASE", "g/b")]);
    let env = env_in(&d, 14);
    let null = synthetic_null(&env, &b.sha256, None);
    let id = run(&spec(RunKind::Calibration, &b, &c, 2, &[], Some(&null)), &env).unwrap();
    let r = record(&env, &id);
    assert_eq!(r["status"], "NOISE_GATE_FAILED", "{r}");
    let s = r["sessions"].as_array().unwrap();
    assert_eq!(s.len(), 4);
    for x in s {
        assert_eq!(x["rejection"], json!({"ProcessFailed": "non-finite median for g/b"}), "{x}");
    }
}

#[test]
fn library_refuses_test_mode_on_real_ledger() {
    let before = std::fs::read(REAL_LEDGER).ok();
    let d = tmpdir("libreal");
    let (b, c) = (arm(&d, "a.sh", "base", &[]), arm(&d, "b.sh", "cand", &[]));
    let env = RunEnv { ledger: PathBuf::from(REAL_LEDGER), ..env_in(&d, 8) };
    let e = run(&spec(RunKind::Null, &b, &c, 1, &[], None), &env).unwrap_err();
    assert!(e.contains("test mode"), "{e}");
    assert_eq!(std::fs::read(REAL_LEDGER).ok(), before);
    assert!(!d.join("r3.lock").exists() && !env.scratch.exists());
}

#[test]
fn ledger_append_subcommand() {
    let d = tmpdir("lappend");
    let (led, body) = (d.join("l.jsonl"), d.join("b.json"));
    std::fs::write(&body, r#"{"rev":"abc","mode":"gate"}"#).unwrap();
    let run = |k: &str| {
        Command::new(env!("CARGO_BIN_EXE_r3"))
            .args(["ledger-append", "--kind", k, "--body-file"]).arg(&body)
            .env("R3_LEDGER", &led).output().unwrap()
    };
    let o = run("tests");
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), "R3-000001");
    assert_eq!(String::from_utf8_lossy(&run("tests").stdout).trim(), "R3-000002");
    let r = ledger::read_all(&led).unwrap();
    assert_eq!((r[0]["kind"].as_str(), r[0]["rev"].as_str()), (Some("tests"), Some("abc")));
    // Profile records are hand-written by the controller too (Task 9 Step 7, DECISIONS R19).
    let o = run("profile");
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), "R3-000003");
    assert_eq!(ledger::read_all(&led).unwrap()[2]["kind"].as_str(), Some("profile"));
    let before = std::fs::read(&led).unwrap();
    // Measurement kinds stay with `r3 run`; test.sh's probe matches this message prefix.
    for k in ["null", "probe", "not-a-kind"] {
        let o = run(k);
        assert!(!o.status.success() && String::from_utf8_lossy(&o.stderr).contains("only --kind tests"), "{k}");
    }
    assert_eq!(std::fs::read(&led).unwrap(), before, "refused kind must write nothing");
    std::fs::write(&body, "[1]").unwrap();
    assert!(!run("tests").status.success());
}

#[test]
fn choose_core_prints_a_measurement_core() {
    let out = Command::new(env!("CARGO_BIN_EXE_r3")).arg("choose-core").output().unwrap();
    assert!(out.status.success());
    let core: usize = String::from_utf8(out.stdout).unwrap().trim().parse().unwrap();
    assert!((2..=15).contains(&core), "core {core}");
}

// ---- round 3: codebases ----

#[test]
fn arms_from_different_codebases_refused() {
    let d = tmpdir("mixed");
    let b = arm(&d, "a.sh", "base", &[]);
    let c = arm(&d, "b.sh", "cand", &[("FAKE_FACTOR", "0.9")]);
    write_manifest_for(&b, None, json!("cqlite"), json!(COMMIT));
    write_manifest_for(&c, None, json!("arrow-rs"), json!(COMMIT));
    // refused in test mode too: a manifest that is present is always checked
    for env in [env_in(&d, 8), real_env_in(&d, 8)] {
        let r = record(&env, &run(&spec(RunKind::Screen, &b, &c, 2, &[], Some("R3-000099")), &env).unwrap());
        assert_eq!(r["status"], "refused", "{r}");
        let reason = r["reason"].as_str().unwrap();
        assert!(reason.contains("codebase") && reason.contains("arrow-rs") && reason.contains("cqlite"), "{reason}");
        assert!(!env.scratch.join("s0").exists(), "no session may run");
    }
}

#[test]
fn arms_from_another_codebase_than_asked_refused() {
    let d = tmpdir("othercb");
    let b = arm(&d, "a.sh", "base", &[]);
    let c = arm(&d, "b.sh", "cand", &[("FAKE_FACTOR", "0.9")]);
    for a in [&b, &c] {
        write_manifest_for(a, None, json!("arrow-rs"), json!(COMMIT));
    }
    let env = real_env_in(&d, 8);
    // --codebase cqlite, both binaries built from arrow-rs
    let r = record(&env, &run(&spec(RunKind::Screen, &b, &c, 2, &[], Some("R3-000099")), &env).unwrap());
    assert_eq!(r["status"], "refused", "{r}");
    let reason = r["reason"].as_str().unwrap();
    assert!(reason.contains("codebase arrow-rs") && reason.contains("cqlite"), "{reason}");
    assert_eq!(r["codebase"], "cqlite");
}

#[test]
fn manifest_needs_codebase_and_40_hex_commit_outside_test_mode() {
    let d = tmpdir("manifestkeys");
    let b = arm(&d, "a.sh", "base", &[]);
    let c = arm(&d, "b.sh", "cand", &[("FAKE_FACTOR", "0.9")]);
    let env = real_env_in(&d, 8);
    let refused = |what: &str| {
        let r = record(&env, &run(&spec(RunKind::Screen, &b, &c, 2, &[], Some("R3-000099")), &env).unwrap());
        assert_eq!(r["status"], "refused", "{r}");
        assert!(r["reason"].as_str().unwrap().contains(what), "{what}: {r}");
    };
    write_manifest(&c, None);
    write_manifest_for(&b, None, json!("cqlite"), json!("7f9abe36"));
    refused("40-hex commit");
    write_manifest_for(&b, None, Value::Null, json!(COMMIT));
    refused("codebase");
    // round 2's key is not accepted in place of `commit`
    std::fs::write(manifest_path(&b.bin), json!({"codebase": "cqlite", "cqlite_commit": COMMIT, "sha256": b.sha256}).to_string()).unwrap();
    refused("40-hex commit");
    // a manifest written by a script self-test is never a measurement input
    std::fs::write(manifest_path(&b.bin), json!({"codebase": "cqlite", "commit": COMMIT, "sha256": b.sha256, "script_test": true}).to_string()).unwrap();
    refused("script_test");
    write_manifest(&b, None);
    // manifests accepted: the next refusal is a later check
    let r = record(&env, &run(&spec(RunKind::Screen, &b, &c, 2, &[], Some("R3-000099")), &env).unwrap());
    assert!(past_manifest_checks(&r), "{r}");
}

/// True when a real (non-test-mode) CQLite run was refused by a check that comes after the
/// manifest checks: the dataset directory (which exists only once the round 3 base is fetched;
/// no test may depend on that) or, when it is there, the null lookup.
fn past_manifest_checks(r: &Value) -> bool {
    let reason = r["reason"].as_str().unwrap_or("");
    r["status"] == "refused" && (reason.contains("R3-000099") || reason.contains("the dataset root"))
}

#[test]
fn null_from_another_codebase_refused() {
    let d = tmpdir("nullcb");
    let b = arm(&d, "a.sh", "base", &[]);
    let c = arm(&d, "b.sh", "cand", &[("FAKE_FACTOR", "0.9")]);
    let env = env_in(&d, 8);
    let mut body = null_body(&b.sha256, 40, &["g/a", "g/b"], 0.0002, 0.0002);
    body["codebase"] = json!("arrow-rs");
    let null = append_null(&env, body);
    let r = record(&env, &run(&spec(RunKind::Confirm, &b, &c, 2, &[], Some(&null)), &env).unwrap());
    assert_eq!(r["status"], "refused", "{r}");
    assert!(r["reason"].as_str().unwrap().contains("codebase"), "{r}");
}

fn r3(d: &Path, args: &[&str]) -> std::process::Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_r3"));
    cmd.args(args);
    cli_env(&mut cmd, d);
    cmd.output().unwrap()
}

#[test]
fn cli_validates_codebase_and_workload() {
    let d = tmpdir("clicb");
    let (b, c) = (arm(&d, "a.sh", "base", &[]), arm(&d, "b.sh", "cand", &[]));
    let (bp, cp) = (b.bin.to_str().unwrap(), c.bin.to_str().unwrap());
    let run_with = |extra: &[&str]| {
        let mut a = vec!["run", "--kind", "null", "--sessions", "1", "--base", bp, "--cand", cp];
        a.extend_from_slice(extra);
        let o = r3(&d, &a);
        (o.status.success(), String::from_utf8_lossy(&o.stderr).into_owned())
    };
    let (ok, err) = run_with(&["--workload", "read"]);
    assert!(!ok && err.contains("--codebase is required"), "{err}");
    let (ok, err) = run_with(&["--codebase", "scylla", "--workload", "read"]);
    assert!(!ok && err.contains("unknown codebase scylla"), "{err}");
    let (ok, err) = run_with(&["--codebase", "arrow-rs", "--workload", "read"]);
    assert!(!ok && err.contains("read is not a workload of codebase arrow-rs"), "{err}");
    let (ok, err) = run_with(&["--codebase", "cqlite", "--workload", "metadata"]);
    assert!(!ok && err.contains("metadata is not a workload of codebase cqlite"), "{err}");
    assert!(!d.join("ledger.jsonl").exists() && !d.join("scratch").exists(), "nothing may run or be recorded");

    // the workload belongs to the codebase: the run goes ahead, with that codebase's environment
    let (ok, err) = run_with(&["--codebase", "arrow-rs", "--workload", "metadata"]);
    assert!(ok, "{err}");
    let r = ledger::read_all(&d.join("ledger.jsonl")).unwrap().pop().unwrap();
    // (whatever codebases.json gives arrow-rs today: Task 5 fills it in)
    let cfg = r3_referee::codebase::get(&r3_referee::codebase::real_path(), "arrow-rs").unwrap();
    assert_eq!((&r["codebase"], &r["workload"], &r["bench_env"]), (&json!("arrow-rs"), &json!("metadata"), &json!(cfg.env)));
    assert!(r["bench_env"].get("CQLITE_DATASETS_ROOT").is_none());

    // nullband takes and checks the codebase too
    let nb = |cb: &[&str], wl: &str| {
        let mut a = vec!["nullband", "--null", r["id"].as_str().unwrap(), "--workload", wl];
        a.extend_from_slice(cb);
        let o = r3(&d, &a);
        (o.status.success(), String::from_utf8_lossy(&o.stderr).into_owned())
    };
    let (ok, err) = nb(&[], "metadata");
    assert!(!ok && err.contains("--codebase is required"), "{err}");
    let (ok, err) = nb(&["--codebase", "cqlite"], "metadata");
    assert!(!ok && err.contains("not a workload of codebase cqlite"), "{err}");
    let (ok, err) = nb(&["--codebase", "arrow-rs"], "arrow_reader");
    assert!(!ok && err.contains("is for workload"), "{err}");
    // right codebase and workload: the only complaint left is the 1-session null
    let (ok, err) = nb(&["--codebase", "arrow-rs"], "metadata");
    assert!(!ok && err.contains("1 valid session"), "{err}");
}

#[test]
fn cli_reads_another_codebases_file_only_in_test_mode() {
    let d = tmpdir("clicfg");
    let (b, c) = (arm(&d, "a.sh", "base", &[("FAKE_ENVDUMP", "1")]), arm(&d, "b.sh", "cand", &[("FAKE_ENVDUMP", "1")]));
    let cfg = d.join("codebases.json");
    std::fs::write(&cfg, json!({"fix": {"clone": &d, "worktrees": "w", "package": "p", "workloads": ["wl"], "env": {"FAKE_CFG": "cfg-value"}}}).to_string()).unwrap();
    let args = |kind: &'static str| vec!["run", "--kind", kind, "--codebase", "fix", "--workload", "wl", "--sessions", "1", "--base", b.bin.to_str().unwrap(), "--cand", c.bin.to_str().unwrap()];
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_r3"));
    cmd.args(args("null")).env("R3_CODEBASES", &cfg);
    cli_env(&mut cmd, &d);
    let o = cmd.output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let text = std::fs::read_to_string(d.join("scratch/s0/base.envdump")).unwrap();
    assert!(text.contains("FAKE_CFG=cfg-value") && text.contains("CQLITE_DATASETS_ROOT=<unset>"), "{text}");
    // outside test mode only round3/codebases.json is read
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_r3"));
    cmd.args(args("null")).env("R3_CODEBASES", &cfg);
    cli_env(&mut cmd, &d);
    cmd.env_remove("R3_TEST_MODE").env("R3_SCRATCH", d.join("scratch2"));
    let o = cmd.output().unwrap();
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(!o.status.success() && err.contains("R3_CODEBASES") && err.contains("test mode"), "{err}");
    assert!(!d.join("scratch2").exists());
}

// ---- round 3: session counts by target-set size (D3-4) ----

const FOUR: [&str; 4] = ["g/a", "g/b", "g/c", "g/d"];
const FOUR_CASES: (&str, &str) = ("FAKE_CASES", "g/a,g/b,g/c,g/d");

#[test]
fn nullband_uses_first_20_valid_sessions_for_four_or_more_targets() {
    let d = tmpdir("nb20");
    let env = env_in(&d, 8);
    // first 20 valid sessions tight, the next 20 loose
    let id = append_null(&env, null_body("ab", 40, &FOUR, 0.0002, 0.004));
    let r = record(&env, &id);
    let t = |n: usize| FOUR[..n].iter().map(|s| s.to_string()).collect::<Vec<_>>();
    // the same record cut to its first 21 stored sessions (1 rejected + 20 valid)
    let mut first20 = r.clone();
    first20["sessions"].as_array_mut().unwrap().truncate(21);

    // the band is over exactly the first `n` valid sessions asked for (the rejected one is skipped)
    let four = null_band(&r, "read", &t(4), 20).unwrap();
    assert_eq!((four.target_cases, four.sessions_used, four.sessions_valid), (4, 20, 40));
    let cut = null_band(&first20, "read", &t(4), 20).unwrap();
    assert_eq!((four.b_targets, four.b_workload), (cut.b_targets, cut.b_workload), "only the first 20 valid sessions count");

    let three = null_band(&r, "read", &t(3), 40).unwrap();
    assert_eq!((three.target_cases, three.sessions_used), (3, 40));
    assert!(three.b_workload > 2.0 * four.b_workload, "{} vs {}", three.b_workload, four.b_workload);
    assert!(three.b_targets.unwrap() > 2.0 * four.b_targets.unwrap());
    // a small target set has a 20-session band too (a proposal uses it, D3-13)
    let three20 = null_band(&r, "read", &t(3), 20).unwrap();
    assert_eq!(three20.b_targets, null_band(&first20, "read", &t(3), 20).unwrap().b_targets);
    assert!(three20.b_targets.unwrap() < three.b_targets.unwrap());

    // no targets = the whole workload = its case count (4 here)
    let whole = null_band(&r, "read", &[], 20).unwrap();
    assert_eq!((whole.target_cases, whole.sessions_used, whole.b_targets), (4, 20, None));
    assert_eq!(whole.b_workload, four.b_workload);
    // a repeated target is one case
    assert_eq!(null_band(&r, "read", &["g/a".to_string(), "g/a".to_string()], 40).unwrap().target_cases, 1);

    // 20 valid sessions cannot give a 40-session band, and 19 give none
    let e = null_band(&first20, "read", &t(3), 40).unwrap_err();
    assert!(e.contains("20 valid sessions") && e.contains("needs 40"), "{e}");
    first20["sessions"].as_array_mut().unwrap().truncate(20);
    let e = null_band(&first20, "read", &t(4), 20).unwrap_err();
    assert!(e.contains("19 valid sessions") && e.contains("needs 20"), "{e}");
}

/// Plan Task 2's "done when": a 3-case target set cannot be confirmed at 20 sessions without
/// `protocol_deviation: true`. D3-13: such a run reports intervals and no verdict.
#[test]
fn three_case_confirm_at_20_sessions_is_a_protocol_deviation() {
    let d = tmpdir("dev3");
    let b = arm(&d, "a.sh", "base", &[FOUR_CASES, FAST[0]]);
    let c = arm(&d, "b.sh", "cand", &[FOUR_CASES, FAST[0], ("FAKE_FACTOR", "0.8")]);
    let env = env_in(&d, 6);
    let null = append_null(&env, null_body(&b.sha256, 40, &FOUR, 0.0002, 0.004));
    for kind in [RunKind::Confirm, RunKind::Calibration] {
        let id = run(&spec(kind, &b, &c, 20, &FOUR[..3], Some(&null)), &env).unwrap();
        let r = record(&env, &id);
        assert_eq!(r["status"], "OK", "{r}");
        assert_eq!(r["protocol_deviation"], true);
        assert_eq!((&r["target_cases"], &r["sessions_protocol"], &r["sessions_requested"]), (&json!(3), &json!(40), &json!(20)));
        assert_eq!(r["sessions_completed"], 20);
        // no verdict at an off-protocol count; the intervals are there
        assert!(r.get("verdict").is_none() && r.get("verdicts").is_none(), "{kind:?}: {r}");
        let near = |v: &Value| (v.as_f64().unwrap() - 0.8).abs() < 0.005;
        assert!(near(&r["target_interval"]["point"]) && near(&r["workload_interval"]["point"]) && near(&r["results"]["g/a"]["point"]), "{r}");
        // the band is the protocol's (40 sessions for 3 cases), not the count that was asked for
        assert_eq!(r["band_sessions"], 40);
        let band = null_band(&record(&env, &null), "read", &r3_targets(&FOUR[..3]), 40).unwrap();
        assert_eq!((r["b_targets"].as_f64(), r["b_workload"].as_f64()), (band.b_targets, Some(band.b_workload)));
        assert_eq!(r["T"].as_f64().unwrap(), (2.0 * band.b_targets.unwrap().max(band.b_workload)).max(0.05));
        let md = String::from_utf8(r3(&d, &["report", &id]).stdout).unwrap();
        assert!(md.contains("protocol deviation") && md.contains("20 sessions requested, protocol is 40"), "{md}");
        assert!(md.contains("no verdict") && !md.contains("verdict: **"), "{md}");
    }
    // at the protocol's 40 the same confirmation has its verdict
    let r = record(&env, &run(&spec(RunKind::Confirm, &b, &c, 40, &FOUR[..3], Some(&null)), &env).unwrap());
    assert_eq!((&r["protocol_deviation"], &r["verdict"], &r["verdicts"]["targets"]["verdict"]), (&json!(false), &json!("WON"), &json!("WON")));
    assert!(r.get("target_interval").is_none());
}

fn r3_targets(t: &[&str]) -> Vec<String> {
    t.iter().map(|s| s.to_string()).collect()
}

#[test]
fn default_session_count_follows_the_target_set_size() {
    let d = tmpdir("defaults");
    let b = arm(&d, "a.sh", "base", &[FOUR_CASES, FAST[0]]);
    let c = arm(&d, "b.sh", "cand", &[FOUR_CASES, FAST[0], ("FAKE_FACTOR", "1.2")]);
    let env = env_in(&d, 7);
    let null = append_null(&env, null_body(&b.sha256, 40, &FOUR, 0.0002, 0.004));
    let go = |kind: RunKind, targets: &[&str]| {
        let id = run(&RunSpec { sessions: None, ..spec(kind, &b, &c, 0, targets, Some(&null)) }, &env).unwrap();
        record(&env, &id)
    };
    // 4 target cases: 20 sessions, band from the null's first 20
    let r = go(RunKind::Confirm, &FOUR);
    assert_eq!(r["status"], "OK", "{r}");
    assert_eq!((&r["target_cases"], &r["sessions_protocol"], &r["sessions_completed"], &r["band_sessions"]), (&json!(4), &json!(20), &json!(20), &json!(20)));
    assert_eq!(r["protocol_deviation"], false);
    assert_eq!(r["verdict"], "LOST");
    // 3 target cases: 40 sessions, band from all 40 (calibration follows the same rule)
    let r = go(RunKind::Calibration, &FOUR[..3]);
    assert_eq!(r["status"], "OK", "{r}");
    assert_eq!((&r["target_cases"], &r["sessions_protocol"], &r["sessions_completed"], &r["band_sessions"]), (&json!(3), &json!(40), &json!(40), &json!(40)));
    assert_eq!(r["protocol_deviation"], false);
    // no targets file: the whole workload, 4 cases here
    let r = go(RunKind::Confirm, &[]);
    assert_eq!((&r["target_cases"], &r["sessions_protocol"], &r["band_sessions"]), (&json!(4), &json!(20), &json!(20)));
}

/// D3-13: the band comes from as many valid null sessions as the run's protocol session count.
#[test]
fn band_follows_the_protocol_session_count() {
    let d = tmpdir("bandrule");
    let b = arm(&d, "a.sh", "base", &[FOUR_CASES, FAST[0]]);
    let c = arm(&d, "b.sh", "cand", &[FOUR_CASES, FAST[0], ("FAKE_FACTOR", "1.2")]);
    let env = env_in(&d, 7);
    let null = append_null(&env, null_body(&b.sha256, 40, &FOUR, 0.0002, 0.004));
    let nrec = record(&env, &null);
    // (kind, target cases, protocol sessions, band sessions)
    let table = [
        (RunKind::Proposal, 1, 20, 20),   // a proposal is 20 sessions on any target set
        (RunKind::Proposal, 4, 20, 20),
        (RunKind::Crosscheck, 1, 10, 20), // no verdict; the 20-session band, as in round 2
        (RunKind::Crosscheck, 4, 10, 20),
        (RunKind::Screen, 1, 5, 40),      // the band its confirmation would use
        (RunKind::Screen, 4, 5, 20),
    ];
    for (kind, n, sessions, band_sessions) in table {
        let id = run(&RunSpec { sessions: None, ..spec(kind, &b, &c, 0, &FOUR[..n], Some(&null)) }, &env).unwrap();
        let r = record(&env, &id);
        assert_eq!(r["status"], "OK", "{kind:?} {n}: {r}");
        assert_eq!((&r["sessions_protocol"], &r["sessions_completed"], &r["protocol_deviation"]), (&json!(sessions), &json!(sessions), &json!(false)), "{kind:?} {n}");
        assert_eq!(r["band_sessions"], band_sessions, "{kind:?} on {n} target cases");
        let band = null_band(&nrec, "read", &r3_targets(&FOUR[..n]), band_sessions).unwrap();
        assert_eq!((r["b_targets"].as_f64(), r["b_workload"].as_f64()), (band.b_targets, Some(band.b_workload)), "{kind:?} {n}");
        assert_eq!(r["T"].as_f64(), Some(band.t()), "{kind:?} {n}");
    }
    // a proposal on a small set needs only 20 valid null sessions; its confirmation would need 40
    let short = append_null(&env, null_body(&b.sha256, 20, &FOUR, 0.0002, 0.0002));
    let r = record(&env, &run(&RunSpec { sessions: None, ..spec(RunKind::Proposal, &b, &c, 0, &FOUR[..1], Some(&short)) }, &env).unwrap());
    assert_eq!((&r["status"], &r["band_sessions"], &r["verdict"]), (&json!("OK"), &json!(20), &json!("LOST")), "{r}");
    let r = record(&env, &run(&spec(RunKind::Screen, &b, &c, 5, &FOUR[..1], Some(&short)), &env).unwrap());
    assert!(r["status"] == "refused" && r["reason"].as_str().unwrap().contains("needs 40"), "{r}");
}

#[test]
fn short_null_cannot_back_a_small_target_set() {
    let d = tmpdir("shortnull");
    let b = arm(&d, "a.sh", "base", &[FOUR_CASES, FAST[0]]);
    let c = arm(&d, "b.sh", "cand", &[FOUR_CASES, FAST[0], ("FAKE_FACTOR", "0.8")]);
    let env = env_in(&d, 9);
    let null = append_null(&env, null_body(&b.sha256, 20, &FOUR, 0.0002, 0.0002));
    let r = record(&env, &run(&spec(RunKind::Confirm, &b, &c, 2, &FOUR[..3], Some(&null)), &env).unwrap());
    assert_eq!(r["status"], "refused", "{r}");
    let reason = r["reason"].as_str().unwrap();
    assert!(reason.contains("20 valid sessions") && reason.contains("needs 40"), "{reason}");
    assert_eq!((&r["target_cases"], &r["sessions_protocol"]), (&json!(3), &json!(40)));
    for k in ["verdict", "verdicts", "T", "b_targets", "b_workload", "results"] {
        assert!(r.get(k).is_none(), "{k} present: {r}");
    }
    assert!(!env.scratch.join("s0").exists(), "no session may run");
    // the same null does back a 4-case target set
    let r = record(&env, &run(&spec(RunKind::Confirm, &b, &c, 20, &FOUR, Some(&null)), &env).unwrap());
    assert_eq!(r["status"], "OK", "{r}");
    assert_eq!((&r["band_sessions"], &r["verdict"]), (&json!(20), &json!("WON")));
}

// ---- round 3: kind probe ----

#[test]
fn probe_has_ratios_and_counters_but_no_verdict() {
    let d = tmpdir("probe");
    let b = arm(&d, "a.sh", "base", &[("FAKE_ENVDUMP", "1")]);
    let c = arm(&d, "b.sh", "cand", &[("FAKE_ENVDUMP", "1"), ("FAKE_FACTOR", "1.02"), ("FAKE_PROBE", r#"{"window_covered": 7, "parses": {"hit": 3, "miss": 1}}"#)]);
    let env = env_in(&d, 10);
    let null = synthetic_null(&env, &b.sha256, None);
    // no --sessions: a probe is 5 sessions
    let id = run(&RunSpec { sessions: None, ..spec(RunKind::Probe, &b, &c, 0, &["g/a"], Some(&null)) }, &env).unwrap();
    let r = record(&env, &id);
    assert_eq!((&r["kind"], &r["status"]), (&json!("probe"), &json!("OK")), "{r}");
    assert_eq!((&r["sessions_protocol"], &r["sessions_completed"], &r["protocol_deviation"]), (&json!(5), &json!(5), &json!(false)));
    assert_eq!(r["provisional"], true);
    for k in ["verdict", "verdicts", "T", "T_workload", "b_targets", "b_workload", "b", "regressions", "null_sessions_used", "band_sessions"] {
        assert!(r.get(k).is_none(), "{k} in a probe record: {r}");
    }
    assert!(!r.to_string().contains("REGRESSION"), "a probe has no T to flag a regression with");
    // per-case and target ratios
    let near = |v: &Value, x: f64| (v.as_f64().unwrap() - x).abs() < 0.005;
    assert!(near(&r["results"]["g/a"]["point"], 1.02) && near(&r["results"]["g/b"]["point"], 1.02), "{}", r["results"]);
    assert!(r["results"]["g/a"]["lo"].is_number() && r["results"]["g/a"]["hi"].is_number());
    assert!(near(&r["target_interval"]["point"], 1.02) && near(&r["workload_interval"]["point"], 1.02));
    assert_eq!(r["sessions"][0]["cases"]["g/a"]["ratio"].as_f64().map(|x| (x - 1.02).abs() < 0.005), Some(true));
    // counters: one entry per valid session, each arm's file parsed; the base wrote none
    let pc = r["probe_counters"].as_array().unwrap();
    assert_eq!(pc.len(), 5);
    let mut paths = std::collections::BTreeSet::new();
    for (i, e) in pc.iter().enumerate() {
        assert_eq!((&e["index"], &e["attempt"]), (&json!(i), &json!(i)));
        assert_eq!(e["base"], Value::Null);
        assert_eq!(e["cand"], json!({"window_covered": 7, "parses": {"hit": 3, "miss": 1}}));
        for role in ["base", "cand"] {
            let p = envdump(&env, i as u32, role)["R3_PROBE_OUT"].clone();
            assert!(Path::new(&p).starts_with(&env.scratch), "{p} is not under scratch");
            assert!(paths.insert(p), "R3_PROBE_OUT repeated");
        }
    }
    assert_eq!(paths.len(), 10, "one file per process");
    let md = String::from_utf8(r3(&d, &["report", &id]).stdout).unwrap();
    assert!(md.contains("probe") && md.contains("no verdict") && !md.contains("verdict: **"), "{md}");
}

#[test]
fn probe_needs_no_null_and_survives_bad_counter_files() {
    let d = tmpdir("probenonull");
    let b = arm(&d, "a.sh", "base", &[("FAKE_PROBE", "not json {")]);
    let c = arm(&d, "b.sh", "cand", &[("FAKE_FACTOR", "0.99"), ("FAKE_PROBE", "[1, 2]")]);
    let env = env_in(&d, 11);
    let id = run(&spec(RunKind::Probe, &b, &c, 2, &[], None), &env).unwrap();
    let r = record(&env, &id);
    assert_eq!(r["status"], "OK", "{r}");
    assert_eq!((&r["null_ref"], &r["target_cases"], &r["protocol_deviation"]), (&Value::Null, &json!(2), &json!(true)));
    assert!(r.get("target_interval").is_none() && r["workload_interval"]["point"].is_number());
    let pc = r["probe_counters"].as_array().unwrap();
    assert_eq!(pc.len(), 2);
    assert_eq!(pc[0]["cand"], json!([1, 2]));
    assert!(pc[0]["base"]["unreadable"].as_str().unwrap().contains("not JSON"), "{}", pc[0]["base"]);
    for k in ["verdict", "verdicts", "T", "b_targets", "b_workload"] {
        assert!(r.get(k).is_none(), "{k}");
    }
    // a probe given a null is checked against it like any other run
    let null = synthetic_null(&env, "0000", None);
    let r = record(&env, &run(&spec(RunKind::Probe, &b, &c, 2, &[], Some(&null)), &env).unwrap());
    assert_eq!(r["status"], "refused", "{r}");
    // other kinds still need one
    let r = record(&env, &run(&spec(RunKind::Screen, &b, &c, 2, &[], None), &env).unwrap());
    assert!(r["status"] == "refused" && r["reason"].as_str().unwrap().contains("needs --null"), "{r}");
}

#[test]
fn cli_runs_a_probe() {
    let d = tmpdir("cliprobe");
    let b = arm(&d, "a.sh", "base", &[]);
    let c = arm(&d, "b.sh", "cand", &[("FAKE_FACTOR", "0.99"), ("FAKE_PROBE", r#"{"n": 1}"#)]);
    let o = r3(&d, &["run", "--kind", "probe", "--codebase", "cqlite", "--workload", "read", "--base", b.bin.to_str().unwrap(), "--cand", c.bin.to_str().unwrap()]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let r = ledger::read_all(&d.join("ledger.jsonl")).unwrap().pop().unwrap();
    assert_eq!((&r["kind"], &r["sessions_completed"], &r["probe_counters"][4]["cand"]), (&json!("probe"), &json!(5), &json!({"n": 1})));
    assert!(r.get("verdict").is_none() && r.get("T").is_none());
}

// ---- round 3: Task 2 review fixes ----

/// A: the targets file is a set of case ids of the workload.
#[test]
fn targets_file_is_checked() {
    let d = tmpdir("targetsfile");
    let env = env_in(&d, 8);
    let id = synthetic_null(&env, "ab", None);
    let nb = |text: &str| {
        let tf = d.join("t.json");
        std::fs::write(&tf, text).unwrap();
        let o = r3(&d, &["nullband", "--null", &id, "--codebase", "cqlite", "--workload", "read", "--targets", tf.to_str().unwrap()]);
        (o.status.success(), String::from_utf8_lossy(&o.stderr).into_owned())
    };
    let (ok, err) = nb(r#"["g/a", "g/b", "g/a"]"#);
    assert!(!ok && err.contains("duplicate target g/a"), "{err}");
    let (ok, err) = nb("[]");
    assert!(!ok && err.contains("empty"), "{err}");
    let (ok, err) = nb(r#"["g/a", "g/b"]"#);
    assert!(ok, "{err}");
    // the same checks guard `r3 run`, before anything is recorded
    let (b, c) = (arm(&d, "a.sh", "base", &[]), arm(&d, "b.sh", "cand", &[("FAKE_FACTOR", "0.9")]));
    std::fs::write(d.join("t.json"), r#"["g/a", "g/a"]"#).unwrap();
    let before = std::fs::read(&env.ledger).unwrap();
    let o = r3(&d, &["run", "--kind", "screen", "--codebase", "cqlite", "--workload", "read", "--null", &id, "--targets", d.join("t.json").to_str().unwrap(),
        "--base", b.bin.to_str().unwrap(), "--cand", c.bin.to_str().unwrap()]);
    assert!(!o.status.success() && String::from_utf8_lossy(&o.stderr).contains("duplicate target"));
    assert_eq!(std::fs::read(&env.ledger).unwrap(), before);
}

/// A: a target that is not a case of the workload (of its null) is refused; no session runs.
#[test]
fn unknown_target_id_refused() {
    let d = tmpdir("unknowntarget");
    let b = arm(&d, "a.sh", "base", &[]);
    let c = arm(&d, "b.sh", "cand", &[("FAKE_FACTOR", "0.9")]);
    let env = env_in(&d, 8);
    let null = synthetic_null(&env, &b.sha256, None);
    for kind in [RunKind::Confirm, RunKind::Screen, RunKind::Probe] {
        let r = record(&env, &run(&spec(kind, &b, &c, 2, &["g/a", "g/zzz"], Some(&null)), &env).unwrap());
        assert_eq!(r["status"], "refused", "{kind:?}: {r}");
        assert!(r["reason"].as_str().unwrap().contains("target g/zzz is not a case"), "{kind:?}: {r}");
    }
    assert!(!env.scratch.join("s0").exists(), "no session may run");
}

/// C: outside test mode a binary built from another bench target than --workload is refused.
#[test]
fn manifest_bench_must_be_the_workload() {
    let d = tmpdir("benchname");
    let b = arm(&d, "a.sh", "base", &[]);
    let c = arm(&d, "b.sh", "cand", &[("FAKE_FACTOR", "0.9")]);
    write_manifest(&b, None);
    write_manifest_bench(&c, None, json!("cqlite"), json!(COMMIT), "decode");
    let env = real_env_in(&d, 8);
    let r = record(&env, &run(&spec(RunKind::Screen, &b, &c, 2, &[], Some("R3-000099")), &env).unwrap());
    assert_eq!(r["status"], "refused", "{r}");
    let reason = r["reason"].as_str().unwrap();
    assert!(reason.contains("bench decode") && reason.contains("workload read"), "{reason}");
    // test mode stays free of the rule
    let env = env_in(&d, 8);
    let r = record(&env, &run(&spec(RunKind::Screen, &b, &c, 2, &[], Some("R3-000099")), &env).unwrap());
    assert!(r["reason"].as_str().unwrap().contains("R3-000099"), "{r}");
}

/// C: a null of another workload cannot back a run (through `run`, not only `nullband`).
#[test]
fn null_of_another_workload_refused() {
    let d = tmpdir("nullwl");
    let b = arm(&d, "a.sh", "base", &[]);
    let c = arm(&d, "b.sh", "cand", &[("FAKE_FACTOR", "0.9")]);
    let env = env_in(&d, 8);
    let mut body = null_body(&b.sha256, 40, &["g/a", "g/b"], 0.0002, 0.0002);
    body["workload"] = json!("decode");
    let null = append_null(&env, body);
    for kind in [RunKind::Confirm, RunKind::Probe] {
        let r = record(&env, &run(&spec(kind, &b, &c, 2, &[], Some(&null)), &env).unwrap());
        assert_eq!(r["status"], "refused", "{r}");
        assert!(r["reason"].as_str().unwrap().contains("is for workload"), "{r}");
    }
}

/// D: outside test mode the base arm is the codebase's recorded base commit, for every kind.
#[test]
fn base_arm_must_be_the_recorded_base_commit() {
    let d = tmpdir("basecommit");
    let b = arm(&d, "a.sh", "base", &[]);
    let b2 = arm(&d, "a2.sh", "base", &[]);
    let c = arm(&d, "b.sh", "cand", &[("FAKE_FACTOR", "0.9")]);
    const OTHER: &str = "00000000000000000000000000000000000000aa";
    for a in [&b, &b2] {
        write_manifest_for(a, None, json!("cqlite"), json!(OTHER));
    }
    write_manifest(&c, None);
    let env = real_env_in(&d, 8); // base_commit: COMMIT
    let kinds = [RunKind::Calibration, RunKind::Screen, RunKind::Confirm, RunKind::Crosscheck, RunKind::Proposal, RunKind::Probe];
    for kind in kinds {
        let r = record(&env, &run(&spec(kind, &b, &c, 2, &[], Some("R3-000099")), &env).unwrap());
        assert_eq!(r["status"], "refused", "{kind:?}: {r}");
        let reason = r["reason"].as_str().unwrap();
        assert!(reason.contains("base_commit") && reason.contains(OTHER) && reason.contains(COMMIT), "{kind:?}: {reason}");
    }
    let r = record(&env, &run(&spec(RunKind::Null, &b, &b2, 1, &[], None), &env).unwrap());
    assert!(r["status"] == "refused" && r["reason"].as_str().unwrap().contains("base_commit"), "null: {r}");
    // a codebase whose base commit is not recorded yet cannot be measured at all
    for a in [&b, &b2] {
        write_manifest(a, None);
    }
    let unset = RunEnv { base_commit: None, ..real_env_in(&d, 8) };
    let r = record(&unset, &run(&spec(RunKind::Null, &b, &b2, 1, &[], None), &unset).unwrap());
    assert_eq!(r["status"], "refused", "{r}");
    assert!(r["reason"].as_str().unwrap().contains("no base_commit"), "{r}");
    assert!(!env.scratch.join("s0").exists(), "no session may run");
    // the candidate is free to be any commit; with the base right the run gets past this check
    write_manifest_for(&c, None, json!("cqlite"), json!(OTHER));
    let r = record(&env, &run(&spec(RunKind::Screen, &b, &c, 2, &[], Some("R3-000099")), &env).unwrap());
    assert!(past_manifest_checks(&r), "{r}");
    // test mode: no base commit, any manifest commit
    let t = env_in(&d, 8);
    write_manifest_for(&b, None, json!("cqlite"), json!(OTHER));
    let r = record(&t, &run(&spec(RunKind::Screen, &b, &c, 2, &[], Some("R3-000099")), &t).unwrap());
    assert!(r["reason"].as_str().unwrap().contains("R3-000099"), "{r}");
}

/// E: a null that was itself off protocol backs nothing.
#[test]
fn off_protocol_null_refused() {
    let d = tmpdir("devnull");
    let b = arm(&d, "a.sh", "base", &[]);
    let c = arm(&d, "b.sh", "cand", &[("FAKE_FACTOR", "0.9")]);
    let env = env_in(&d, 8);
    let mut body = null_body(&b.sha256, 40, &["g/a", "g/b"], 0.0002, 0.0002);
    body["protocol_deviation"] = json!(true);
    let null = append_null(&env, body);
    for kind in [RunKind::Confirm, RunKind::Screen, RunKind::Probe] {
        let r = record(&env, &run(&spec(kind, &b, &c, 2, &[], Some(&null)), &env).unwrap());
        assert_eq!(r["status"], "refused", "{kind:?}: {r}");
        assert!(r["reason"].as_str().unwrap().contains("protocol_deviation"), "{kind:?}: {r}");
    }
    assert!(!env.scratch.join("s0").exists());
}

/// J: a counter file larger than 64 KiB is not stored.
#[test]
fn oversized_probe_file_is_not_stored() {
    let d = tmpdir("bigprobe");
    let big = format!("[{}0]", "0,".repeat(40_000)); // valid JSON, 80 003 bytes
    let b = arm(&d, "a.sh", "base", &[("FAKE_PROBE", r#"{"n": 1}"#)]);
    let c = arm(&d, "b.sh", "cand", &[("FAKE_FACTOR", "0.99"), ("FAKE_PROBE", &big)]);
    let env = env_in(&d, 11);
    let r = record(&env, &run(&spec(RunKind::Probe, &b, &c, 1, &[], None), &env).unwrap());
    assert_eq!(r["status"], "OK", "{r}");
    assert_eq!(r["probe_counters"][0]["base"], json!({"n": 1}));
    assert_eq!(r["probe_counters"][0]["cand"], json!({"error": "too large", "bytes": big.len()}));
}

// ---- round 3: Task 2b (case filters D3-17, bench cwd) ----

const THREE_CASES: (&str, &str) = ("FAKE_CASES", "g/a,g/b,h/c(2)");
const FILTER: &str = r"^(g/a|h/c\(2\))$";

fn filtered_env(d: &Path, core: usize, scratch: &str) -> RunEnv {
    RunEnv { case_filter: Some(FILTER.into()), scratch: d.join(scratch), ..env_in(d, core) }
}

/// The workload's filter is Criterion's positional filter for every bench process, both arms,
/// whatever the kind; the record carries it; the workload is the filtered case set.
#[test]
fn case_filter_reaches_every_bench_process_and_is_recorded() {
    let d = tmpdir("filter");
    let vars = [THREE_CASES, FAST[0], ("FAKE_ENVDUMP", "1")];
    let (b, b2) = (arm(&d, "a.sh", "base", &vars), arm(&d, "a2.sh", "base", &vars));
    let c = arm(&d, "b.sh", "cand", &[THREE_CASES, FAST[0], ("FAKE_ENVDUMP", "1"), ("FAKE_FACTOR", "0.9")]);
    let env = filtered_env(&d, 5, "null");
    let null = run(&spec(RunKind::Null, &b, &b2, 40, &[], None), &env).unwrap();
    let n = record(&env, &null);
    assert_eq!(n["status"], "OK", "{n}");
    assert_eq!((&n["case_filter"], &n["cases"], &n["target_cases"]), (&json!(FILTER), &json!(["g/a", "h/c(2)"]), &json!(2)));
    for (kind, sessions, scratch) in [(RunKind::Screen, 1, "screen"), (RunKind::Probe, 1, "probe"), (RunKind::Crosscheck, 1, "cross"), (RunKind::Confirm, 40, "confirm")] {
        let env = filtered_env(&d, 5, scratch);
        let r = record(&env, &run(&spec(kind, &b, &c, sessions, &[], Some(&null)), &env).unwrap());
        assert_eq!(r["status"], "OK", "{kind:?}: {r}");
        assert_eq!(r["case_filter"], FILTER, "{kind:?}");
        assert_eq!(r["cases"], json!(["g/a", "h/c(2)"]), "{kind:?}");
        assert!(r["results"].get("g/b").is_none(), "{kind:?}: a filtered-out case was measured");
        for role in ["base", "cand"] {
            let args = envdump(&env, 0, role)["ARGS"].clone();
            assert_eq!(args, format!("--bench|--warm-up-time|1|--measurement-time|3|--sample-size|50|--noplot|{FILTER}"), "{kind:?} {role}");
        }
    }
    // without a filter no positional argument is passed at all (CQLite, metadata)
    let env = RunEnv { scratch: d.join("plain"), ..env_in(&d, 5) };
    let r = record(&env, &run(&spec(RunKind::Null, &b, &b2, 1, &[], None), &env).unwrap());
    assert_eq!((&r["case_filter"], r["cases"].as_array().unwrap().len()), (&Value::Null, 3));
    assert!(r.as_object().unwrap().contains_key("case_filter"), "the key is always there");
    assert!(envdump(&env, 0, "base")["ARGS"].ends_with("|--noplot"));
}

/// A null taken under another filter (or none) cannot back a run, even if the case sets agree.
#[test]
fn null_with_another_case_filter_refused() {
    let d = tmpdir("filternull");
    let b = arm(&d, "a.sh", "base", &[]);
    let c = arm(&d, "b.sh", "cand", &[("FAKE_FACTOR", "0.9")]);
    let env = RunEnv { case_filter: Some("^g/".into()), ..env_in(&d, 8) };
    let mut other = null_body(&b.sha256, 40, &["g/a", "g/b"], 0.0002, 0.0002);
    other["case_filter"] = json!("^g/(a|b)$");
    let unfiltered = synthetic_null(&env, &b.sha256, None); // no case_filter key at all
    for null in [append_null(&env, other), unfiltered] {
        for kind in [RunKind::Confirm, RunKind::Screen, RunKind::Probe] {
            let r = record(&env, &run(&spec(kind, &b, &c, 2, &[], Some(&null)), &env).unwrap());
            assert_eq!(r["status"], "refused", "{kind:?}: {r}");
            assert!(r["reason"].as_str().unwrap().contains("case filter"), "{kind:?}: {r}");
        }
    }
    // and a filtered null does not back an unfiltered run
    let plain = env_in(&d, 8);
    let mut body = null_body(&b.sha256, 40, &["g/a", "g/b"], 0.0002, 0.0002);
    body["case_filter"] = json!("^g/");
    let null = append_null(&plain, body.clone());
    let r = record(&plain, &run(&spec(RunKind::Screen, &b, &c, 2, &[], Some(&null)), &plain).unwrap());
    assert!(r["status"] == "refused" && r["reason"].as_str().unwrap().contains("case filter"), "{r}");
    // the same filter: accepted
    let r = record(&env, &run(&spec(RunKind::Screen, &b, &c, 2, &[], Some(&null)), &env).unwrap());
    assert_eq!(r["status"], "OK", "{r}");
}

/// Every bench process runs in the codebase's bench directory; a directory that is not there
/// refuses the run.
#[test]
fn bench_cwd_is_applied_recorded_and_must_exist() {
    let d = tmpdir("cwd");
    let cwd = d.join("clone/parquet");
    std::fs::create_dir_all(&cwd).unwrap();
    let vars = [("FAKE_ENVDUMP", "1")];
    let (b, c) = (arm(&d, "a.sh", "base", &vars), arm(&d, "b.sh", "cand", &vars));
    // a relative scratch must still work when the bench runs elsewhere
    let env = RunEnv { bench_cwd: Some(cwd.clone()), ..env_in(&d, 6) };
    let r = record(&env, &run(&spec(RunKind::Null, &b, &c, 1, &[], None), &env).unwrap());
    assert_eq!(r["status"], "OK", "{r}");
    assert_eq!(r["bench_cwd"], json!(cwd));
    for role in ["base", "cand"] {
        assert_eq!(Path::new(&envdump(&env, 0, role)["CWD"]), std::fs::canonicalize(&cwd).unwrap(), "{role}");
    }
    let gone = RunEnv { bench_cwd: Some(d.join("clone/nope")), scratch: d.join("s2"), ..env_in(&d, 6) };
    let r = record(&gone, &run(&spec(RunKind::Null, &b, &c, 1, &[], None), &gone).unwrap());
    assert_eq!(r["status"], "refused", "{r}");
    assert!(r["reason"].as_str().unwrap().contains("bench_cwd") && r["reason"].as_str().unwrap().contains("nope"), "{r}");
    assert!(!gone.scratch.exists());
    // none configured: the record says null and the bench inherits the referee's directory
    let plain = RunEnv { scratch: d.join("s3"), ..env_in(&d, 6) };
    let r = record(&plain, &run(&spec(RunKind::Null, &b, &c, 1, &[], None), &plain).unwrap());
    assert_eq!(r["bench_cwd"], Value::Null);
    assert_eq!(Path::new(&envdump(&plain, 0, "base")["CWD"]), std::env::current_dir().unwrap());
}

/// The CLI takes filter and cwd from codebases.json and from nowhere else.
#[test]
fn cli_takes_filter_and_cwd_from_the_configuration_only() {
    let d = tmpdir("clifilter");
    let vars = [THREE_CASES, ("FAKE_ENVDUMP", "1")];
    let (b, c) = (arm(&d, "a.sh", "base", &vars), arm(&d, "b.sh", "cand", &vars));
    std::fs::create_dir_all(d.join("clone/sub")).unwrap();
    let cfg = d.join("codebases.json");
    std::fs::write(&cfg, json!({"fix": {"clone": d.join("clone"), "worktrees": "w", "package": "p", "workloads": ["wl", "plain"],
        "filters": {"wl": FILTER}, "bench_cwd": "sub"}}).to_string()).unwrap();
    let go = |workload: &str, scratch: &str, extra: &[&str]| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_r3"));
        cmd.args(["run", "--kind", "null", "--codebase", "fix", "--workload", workload, "--sessions", "1", "--base", b.bin.to_str().unwrap(), "--cand", c.bin.to_str().unwrap()]).args(extra);
        cli_env(&mut cmd, &d);
        cmd.env("R3_CODEBASES", &cfg).env("R3_SCRATCH", d.join(scratch)).env("R3_CASE_FILTER", "^g/b$").env("CRITERION_FILTER", "^g/b$");
        let o = cmd.output().unwrap();
        (o.status.success(), String::from_utf8_lossy(&o.stderr).into_owned())
    };
    let (ok, err) = go("wl", "s-wl", &[]);
    assert!(ok, "{err}");
    let r = ledger::read_all(&d.join("ledger.jsonl")).unwrap().pop().unwrap();
    assert_eq!((&r["case_filter"], &r["cases"]), (&json!(FILTER), &json!(["g/a", "h/c(2)"])), "environment variables do not change the filter");
    assert_eq!(r["bench_cwd"], json!(d.join("clone/sub")));
    let (ok, err) = go("plain", "s-plain", &[]);
    assert!(ok, "{err}");
    let r = ledger::read_all(&d.join("ledger.jsonl")).unwrap().pop().unwrap();
    assert_eq!((&r["case_filter"], r["cases"].as_array().unwrap().len()), (&Value::Null, 3));
    for flag in ["--filter", "--case-filter", "--cwd"] {
        let (ok, err) = go("wl", "s-flag", &[flag, "x"]);
        assert!(!ok && err.contains("unknown flag"), "{flag}: {err}");
    }
    // the real file: arrow-rs's D3-17 filters reach a run (test mode, fake bench)
    let o = r3(&d, &["run", "--kind", "null", "--codebase", "arrow-rs", "--workload", "arrow_writer", "--sessions", "1", "--base", b.bin.to_str().unwrap(), "--cand", c.bin.to_str().unwrap()]);
    let r = ledger::read_all(&d.join("ledger.jsonl")).unwrap().pop().unwrap();
    assert_eq!(r["case_filter"], "/default$", "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(r["bench_cwd"], "/home/dev/projects/machsmith/work/arrow-rs-r3/parquet");
}

// ---- round 3: Task 2c (pre-build review) ----

/// A real run on a codebase that is not CQLite, so no check depends on CQLite's dataset
/// directory: manifests for codebase "other" at `COMMIT`, with `features` and `rustc`.
fn other_manifest(a: &Arm, features: &str, rustc: &str) {
    let m = json!({"codebase": "other", "commit": COMMIT, "bench": "read", "features": features, "rustc": rustc, "sha256": a.sha256});
    std::fs::write(manifest_path(&a.bin), m.to_string()).unwrap();
}

fn other_spec(kind: RunKind, b: &Arm, c: &Arm, null: Option<&str>) -> RunSpec {
    RunSpec { codebase: "other".into(), ..spec(kind, b, c, 2, &[], null) }
}

const RUSTC: &str = "rustc 1.97.1 (abc 2026-01-01)";

/// M2: an off-protocol proposal sizing run has intervals and no verdict, like a confirmation.
#[test]
fn off_protocol_proposal_has_no_verdict() {
    let d = tmpdir("devproposal");
    let b = arm(&d, "a.sh", "base", &[FOUR_CASES, FAST[0]]);
    let c = arm(&d, "b.sh", "cand", &[FOUR_CASES, FAST[0], ("FAKE_FACTOR", "0.8")]);
    let env = env_in(&d, 6);
    let null = append_null(&env, null_body(&b.sha256, 40, &FOUR, 0.0002, 0.004));
    let r = record(&env, &run(&spec(RunKind::Proposal, &b, &c, 5, &FOUR[..2], Some(&null)), &env).unwrap());
    assert_eq!((&r["status"], &r["protocol_deviation"], &r["sessions_protocol"]), (&json!("OK"), &json!(true), &json!(20)), "{r}");
    assert!(r.get("verdict").is_none() && r.get("verdicts").is_none(), "{r}");
    assert!(r["target_interval"]["point"].is_number() && r["workload_interval"]["point"].is_number() && r["T"].is_number());
    let r = record(&env, &run(&spec(RunKind::Proposal, &b, &c, 20, &FOUR[..2], Some(&null)), &env).unwrap());
    assert_eq!((&r["protocol_deviation"], &r["verdict"]), (&json!(false), &json!("WON")), "{r}");
    // a screen is provisional at any count and keeps its (provisional) verdict fields
    let r = record(&env, &run(&spec(RunKind::Screen, &b, &c, 2, &FOUR[..2], Some(&null)), &env).unwrap());
    assert!(r["verdict"].is_string() && r["provisional"] == true, "{r}");
}

/// M3: outside test mode the CLI runs only on the real ledger (and the real lock: that half is
/// unit-tested in ledger.rs, `only_the_real_ledger_and_lock_pass_outside_test_mode`, because a CLI
/// test of it would have to name the real ledger). This test never names a real path, so it
/// cannot write to one whatever the code under test does.
#[test]
fn cli_outside_test_mode_refuses_another_ledger() {
    let d = tmpdir("realpaths");
    let (b, c) = (arm(&d, "a.sh", "base", &[]), arm(&d, "b.sh", "cand", &[]));
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_r3"));
    cmd.args(["run", "--kind", "null", "--codebase", "arrow-rs", "--workload", "metadata", "--sessions", "1", "--base", b.bin.to_str().unwrap(), "--cand", c.bin.to_str().unwrap()]);
    cmd.env_remove("R3_TEST_MODE").env_remove("R3_CODEBASES").env("R3_LEDGER", d.join("ledger.jsonl")).env("R3_LOCK", d.join("r3.lock")).env("R3_SCRATCH", d.join("scratch"));
    let o = cmd.output().unwrap();
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(!o.status.success() && err.contains("is not /home/dev/projects/machsmith/round3/results/ledger.jsonl"), "{err}");
    assert!(!d.join("ledger.jsonl").exists() && !d.join("r3.lock").exists() && !d.join("scratch").exists(), "nothing may be created");
}

/// M3, M5: the record says which lock was held, where r3 was started, and where the benches ran.
#[test]
fn record_names_lock_and_directories() {
    let d = tmpdir("hdr");
    let vars = [("FAKE_ENVDUMP", "1")];
    let (b, c) = (arm(&d, "a.sh", "base", &vars), arm(&d, "b.sh", "cand", &vars));
    // the CLI on the real configuration (test mode): CQLite has no bench_cwd, so its benches run
    // in its clone, not in the directory r3 was started from
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_r3"));
    cmd.args(["run", "--kind", "null", "--codebase", "cqlite", "--workload", "read", "--sessions", "1", "--base", b.bin.to_str().unwrap(), "--cand", c.bin.to_str().unwrap()]);
    cli_env(&mut cmd, &d);
    cmd.current_dir(&d);
    let o = cmd.output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let r = ledger::read_all(&d.join("ledger.jsonl")).unwrap().pop().unwrap();
    let clone = "/home/dev/projects/machsmith/work/cqlite-r3";
    assert_eq!(r["bench_cwd"], clone);
    assert_eq!(r["invoked_cwd"], json!(std::fs::canonicalize(&d).unwrap()));
    assert_eq!(r["lock"], json!(d.join("r3.lock")));
    let text = std::fs::read_to_string(d.join("scratch/s0/base.envdump")).unwrap();
    assert!(text.contains(&format!("CWD={clone}\n")), "{text}");
    assert_eq!(r["referee"]["sha256"].as_str().unwrap(), sha256_file(Path::new(env!("CARGO_BIN_EXE_r3"))).unwrap(), "M1: the r3 binary that wrote the record");
}

/// M4: a real CQLite run needs the dataset root to be a directory with something in it. The
/// run's outcome must agree with the rule whatever the state of the real directory is.
#[test]
fn cqlite_dataset_root_must_be_a_non_empty_directory() {
    use r3_referee::run::datasets_dir_problem;
    let d = tmpdir("dsdir");
    assert!(datasets_dir_problem(&d.join("missing")).unwrap().contains("not a readable directory"));
    std::fs::create_dir(d.join("empty")).unwrap();
    assert!(datasets_dir_problem(&d.join("empty")).unwrap().contains("is empty"));
    std::fs::write(d.join("file"), "x").unwrap();
    assert!(datasets_dir_problem(&d.join("file")).is_some());
    assert_eq!(datasets_dir_problem(&d), None, "a directory with an entry");

    let (b, c) = (arm(&d, "a.sh", "base", &[]), arm(&d, "b.sh", "cand", &[("FAKE_FACTOR", "0.9")]));
    write_manifest(&b, None);
    write_manifest(&c, None);
    let env = real_env_in(&d, 8);
    let r = record(&env, &run(&spec(RunKind::Screen, &b, &c, 2, &[], Some("R3-000099")), &env).unwrap());
    assert_eq!(r["status"], "refused");
    match datasets_dir_problem(Path::new(DATASETS_ROOT)) {
        Some(p) => assert_eq!(r["reason"], p.as_str(), "refused for the dataset root, before the null is looked up"),
        None => assert!(r["reason"].as_str().unwrap().contains("R3-000099"), "{r}"),
    }
    // test mode and other codebases are not held to it
    let t = env_in(&d, 8);
    let r = record(&t, &run(&spec(RunKind::Screen, &b, &c, 2, &[], Some("R3-000099")), &t).unwrap());
    assert!(r["reason"].as_str().unwrap().contains("R3-000099"), "{r}");
}

/// M6: both arms built with the same features by the same compiler, and the null's base too.
#[test]
fn arms_and_null_must_share_features_and_compiler() {
    let d = tmpdir("samebuild");
    let b = arm(&d, "a.sh", "base", &[]);
    let c = arm(&d, "b.sh", "cand", &[("FAKE_FACTOR", "0.9")]);
    let env = RunEnv { bench_env: BTreeMap::new(), ..real_env_in(&d, 8) };
    let reason = |null: &str| record(&env, &run(&other_spec(RunKind::Screen, &b, &c, Some(null)), &env).unwrap())["reason"].as_str().unwrap().to_string();
    other_manifest(&b, "x,y", RUSTC);
    other_manifest(&c, "x", RUSTC);
    assert!(reason("R3-000099").contains("differ in features"), "{}", reason("R3-000099"));
    other_manifest(&c, "x,y", "rustc 1.96.1 (def 2025-12-01)");
    let r = reason("R3-000099");
    assert!(r.contains("differ in rustc") && r.contains("1.96.1") && r.contains("1.97.1"), "{r}");
    other_manifest(&c, "x,y", RUSTC);
    assert!(reason("R3-000099").contains("R3-000099"), "same build: on to the null");
    // a real null whose base was built by another compiler
    let mut body = null_body(&b.sha256, 40, &["g/a", "g/b"], 0.0002, 0.0002);
    body["codebase"] = json!("other");
    body.as_object_mut().unwrap().remove("test_mode");
    body["base"]["rev"] = json!({"rustc": "rustc 1.96.1 (def 2025-12-01)"});
    let old = append_null(&env, body.clone());
    let r = reason(&old);
    assert!(r.contains("built by") && r.contains("1.96.1"), "{r}");
    body["base"]["rev"] = json!({"rustc": RUSTC});
    let good = append_null(&env, body);
    let rec = record(&env, &run(&other_spec(RunKind::Screen, &b, &c, Some(&good)), &env).unwrap());
    assert_eq!(rec["status"], "OK", "{rec}");
    // test mode is free of both rules
    other_manifest(&c, "x", "rustc 0");
    let t = RunEnv { scratch: d.join("t"), ..env_in(&d, 8) };
    let rec = record(&t, &run(&other_spec(RunKind::Screen, &b, &c, Some("R3-000099")), &t).unwrap());
    assert!(rec["reason"].as_str().unwrap().contains("R3-000099"), "{rec}");
}

/// A null recorded in test mode never backs a real run.
#[test]
fn test_mode_null_refused_by_a_real_run() {
    let d = tmpdir("testnull");
    let b = arm(&d, "a.sh", "base", &[]);
    let c = arm(&d, "b.sh", "cand", &[("FAKE_FACTOR", "0.9")]);
    other_manifest(&b, "", RUSTC);
    other_manifest(&c, "", RUSTC);
    let env = RunEnv { bench_env: BTreeMap::new(), ..real_env_in(&d, 8) };
    let mut body = null_body(&b.sha256, 40, &["g/a", "g/b"], 0.0002, 0.0002); // test_mode: true
    body["codebase"] = json!("other");
    body["base"]["rev"] = json!({"rustc": RUSTC});
    let null = append_null(&env, body);
    for kind in [RunKind::Confirm, RunKind::Screen, RunKind::Probe] {
        let r = record(&env, &run(&other_spec(kind, &b, &c, Some(&null)), &env).unwrap());
        assert_eq!(r["status"], "refused", "{kind:?}: {r}");
        assert!(r["reason"].as_str().unwrap().contains("is a test-mode record"), "{kind:?}: {r}");
    }
    assert!(!env.scratch.join("s0").exists());
    // the same null does back a test-mode run
    let t = RunEnv { bench_env: BTreeMap::new(), ..env_in(&d, 8) };
    let r = record(&t, &run(&other_spec(RunKind::Screen, &b, &c, Some(&null)), &t).unwrap());
    assert_eq!(r["status"], "OK", "{r}");
}
