//! `r4`: the round 4 referee CLI, a copy of round 3's `r3` with its own ledger (round4/results/ledger.jsonl, L4- ids).
//!
//! Environment: `R3_LEDGER` (or `--ledger`), `R3_LOCK`, `R3_SCRATCH` (optional), and
//! `R3_TEST_MODE=1` (skip the quiet wait, always-quiet probe, records marked `test_mode`;
//! refused on the real ledger). Codebases come from round4/codebases.json; `R3_CODEBASES` may
//! name another file in test mode only.

use r4_referee::codebase::{self, Codebase};
use r4_referee::host::{quiet_wait, Probe, ProcProbe, QuietProbe, QUIET_HOLD, QUIET_MAX_LOAD};
use r4_referee::ledger;
use r4_referee::run::{null_band, run, RunEnv, RunKind, RunSpec, ABORT};
use r4_referee::session::{sha256_file, Arm};
use r4_referee::verdicts::report;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

const USAGE: &str = "usage:
  r3 quiet-wait [--hold-min 10] [--max-load 2.0] [--timeout-h 12]
  r3 run --kind <null|calibration|screen|confirm|crosscheck|proposal|probe> --codebase <C> --workload <W>
         --base <bin> --cand <bin> [--sessions N] [--targets <file.json>] [--rule <id>] [--null <ledger-id>] [--ledger <path>]
         C is a key of round4/codebases.json and W one of its workloads. Sessions default to the protocol's:
         null 40; confirm and calibration 40 on 1 to 3 target cases, 20 on 4 or more; screen and probe 5;
         crosscheck 10; proposal 20. Another N runs and is recorded as protocol_deviation; a confirm or
         calibration at another N records intervals and no verdict.
         A probe needs no --null and its record has no verdict, b or T.
  r3 choose-core
  r3 report <ledger-id> [--ledger <path>]
  r3 nullband --null <ledger-id> --codebase <C> --workload <W> [--targets <file.json>] [--ledger <path>]
         prints the 20-session and the 40-session band of the target set and which each run kind uses:
         a band is over as many valid null sessions as the run's protocol session count (D3-13)
  r3 ledger-append --kind <tests|profile> --body-file <json-object-file> [--ledger <path>]";

extern "C" fn on_signal(_: libc::c_int) {
    ABORT.store(true, Ordering::SeqCst);
}

fn install_signal_handlers() {
    for sig in [libc::SIGINT, libc::SIGTERM] {
        unsafe {
            let mut sa: libc::sigaction = std::mem::zeroed();
            sa.sa_sigaction = on_signal as extern "C" fn(libc::c_int) as usize;
            libc::sigemptyset(&mut sa.sa_mask);
            libc::sigaction(sig, &sa, std::ptr::null_mut());
        }
    }
}

/// `--flag value` pairs plus positionals; every flag takes a value.
fn parse(args: &[String]) -> Result<(BTreeMap<String, String>, Vec<String>), String> {
    let (mut flags, mut pos) = (BTreeMap::new(), Vec::new());
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if let Some(k) = a.strip_prefix("--") {
            let v = it.next().ok_or_else(|| format!("--{k} needs a value"))?;
            if flags.insert(k.to_string(), v.clone()).is_some() {
                return Err(format!("--{k} given twice"));
            }
        } else {
            pos.push(a.clone());
        }
    }
    Ok((flags, pos))
}

fn allow(flags: &BTreeMap<String, String>, known: &[&str]) -> Result<(), String> {
    match flags.keys().find(|k| !known.contains(&k.as_str())) {
        Some(k) => Err(format!("unknown flag --{k}")),
        None => Ok(()),
    }
}

fn need<'a>(flags: &'a BTreeMap<String, String>, k: &str) -> Result<&'a str, String> {
    flags.get(k).map(|s| s.as_str()).ok_or_else(|| format!("--{k} is required"))
}

fn num<T: std::str::FromStr>(flags: &BTreeMap<String, String>, k: &str, default: T) -> Result<T, String> {
    flags.get(k).map_or(Ok(default), |v| v.parse().map_err(|_| format!("--{k}: bad number {v}")))
}

fn ledger_path(flags: &BTreeMap<String, String>) -> Result<PathBuf, String> {
    flags
        .get("ledger")
        .cloned()
        .or_else(|| std::env::var("R3_LEDGER").ok())
        .map(PathBuf::from)
        .ok_or_else(|| "no ledger: pass --ledger or set R3_LEDGER".into())
}

fn read_targets(flags: &BTreeMap<String, String>) -> Result<Vec<String>, String> {
    let Some(f) = flags.get("targets") else { return Ok(Vec::new()) };
    let text = std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))?;
    let targets = serde_json::from_str::<Vec<String>>(&text).map_err(|e| format!("{f}: not a JSON array of strings: {e}"))?;
    // a target set is a non-empty set: "no targets" is said by leaving --targets out
    if targets.is_empty() {
        return Err(format!("{f}: the target list is empty (leave --targets out for the whole workload)"));
    }
    let mut seen = std::collections::BTreeSet::new();
    if let Some(t) = targets.iter().find(|t| !seen.insert(t.as_str())) {
        return Err(format!("{f}: duplicate target {t}"));
    }
    Ok(targets)
}

fn find(ledger_path: &Path, id: &str) -> Result<Value, String> {
    ledger::read_all(ledger_path)?.into_iter().find(|r| r["id"].as_str() == Some(id)).ok_or_else(|| format!("{id} is not in {}", ledger_path.display()))
}

fn arm(name: &str, p: &str) -> Result<Arm, String> {
    let bin = std::fs::canonicalize(p).map_err(|e| format!("{p}: {e}"))?;
    Ok(Arm { name: name.into(), sha256: sha256_file(&bin)?, bin })
}

fn test_mode() -> bool {
    std::env::var("R3_TEST_MODE").as_deref() == Ok("1")
}

/// The codebase `--codebase` names, with `--workload` checked against it. Outside test mode the
/// only configuration read is round4/codebases.json.
fn codebase_of(flags: &BTreeMap<String, String>) -> Result<(String, Codebase), String> {
    let name = need(flags, "codebase")?;
    let real = codebase::real_path();
    let path = match std::env::var("R3_CODEBASES") {
        Ok(p) if test_mode() => PathBuf::from(p),
        Ok(p) if std::fs::canonicalize(&p).ok() != std::fs::canonicalize(&real).ok() => {
            return Err(format!("R3_CODEBASES={p} is honoured in test mode only; a run reads {}", real.display()));
        }
        _ => real,
    };
    let cb = codebase::get(&path, name)?;
    cb.require_workload(name, need(flags, "workload")?)?;
    Ok((name.to_string(), cb))
}

fn cmd_run(flags: &BTreeMap<String, String>) -> Result<i32, String> {
    allow(flags, &["kind", "codebase", "workload", "base", "cand", "sessions", "targets", "rule", "null", "ledger"])?;
    let test_mode = test_mode();
    let ledger_p = ledger_path(flags)?;
    if test_mode && ledger::is_real_ledger(&ledger_p) {
        return Err(format!("test mode (R3_TEST_MODE=1) is refused on the real ledger {}", ledger_p.display()));
    }
    let kind = RunKind::parse(need(flags, "kind")?).ok_or("bad --kind")?;
    let (codebase, cb) = codebase_of(flags)?;
    let workload = need(flags, "workload")?;
    let lock = std::env::var("R3_LOCK").map_err(|_| "R3_LOCK is not set (source round3/env.sh)")?;
    let scratch = std::env::var("R3_SCRATCH").map(PathBuf::from).unwrap_or_else(|_| {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        std::env::temp_dir().join(format!("r3-scratch-{t}-{}", std::process::id()))
    });
    let spec = RunSpec {
        kind,
        codebase,
        workload: workload.into(),
        base: arm("base", need(flags, "base")?)?,
        cand: arm("cand", need(flags, "cand")?)?,
        sessions: match flags.get("sessions") {
            Some(v) => Some(v.parse().map_err(|_| format!("--sessions: bad number {v}"))?),
            None => None,
        },
        targets: read_targets(flags)?,
        rule: flags.get("rule").cloned(),
        null_ref: flags.get("null").cloned(),
    };
    // Every bench process runs in the codebase's bench directory, or in its clone when it has
    // none: never in whatever directory r3 was started from. Both are under machsmith's work/;
    // only test mode may point elsewhere.
    let bench_cwd = cb.effective_bench_cwd();
    if !test_mode && !bench_cwd.starts_with(Path::new(ledger::MACHSMITH_DIR).join("work")) {
        return Err(format!("the bench directory {} is not under {}/work", bench_cwd.display(), ledger::MACHSMITH_DIR));
    }
    let bench_cwd = Some(bench_cwd);
    if !test_mode {
        ledger::require_real_paths(&ledger_p, Path::new(&lock))?;
    }
    let probe: Arc<dyn Probe + Send + Sync> = if test_mode { Arc::new(QuietProbe) } else { Arc::new(ProcProbe) };
    let env = RunEnv { ledger: ledger_p.clone(), lock: PathBuf::from(lock), scratch, probe, quiet: !test_mode,
        test_mode,
        case_filter: cb.filter(workload).map(String::from),
        bench_cwd,
        bench_env: cb.env,
        base_commit: cb.base_commit,
    };
    install_signal_handlers();
    let id = run(&spec, &env)?;
    let status = find(&ledger_p, &id)?["status"].as_str().unwrap_or("?").to_string();
    println!("{id} {status}");
    Ok(if status == "OK" { 0 } else { 2 })
}

fn cmd_quiet_wait(flags: &BTreeMap<String, String>) -> Result<i32, String> {
    allow(flags, &["hold-min", "max-load", "timeout-h"])?;
    let hold = num(flags, "hold-min", QUIET_HOLD.as_secs() as f64 / 60.0)?;
    let max_load = num(flags, "max-load", QUIET_MAX_LOAD)?;
    let timeout = num(flags, "timeout-h", 12.0f64)?;
    let snap = quiet_wait(
        &ProcProbe,
        Duration::from_secs_f64(hold * 60.0),
        max_load,
        Duration::from_secs_f64(timeout * 3600.0),
        &mut |d| std::thread::sleep(d),
    )?;
    println!("{}", json!(snap));
    Ok(0)
}

fn cmd_choose_core() -> Result<i32, String> {
    println!("{}", r4_referee::host::choose_core(&ProcProbe));
    Ok(0)
}

fn cmd_nullband(flags: &BTreeMap<String, String>) -> Result<i32, String> {
    allow(flags, &["null", "codebase", "workload", "targets", "ledger"])?;
    let (codebase, _) = codebase_of(flags)?;
    let rec = find(&ledger_path(flags)?, need(flags, "null")?)?;
    if rec["codebase"].as_str() != Some(codebase.as_str()) {
        return Err(format!("null {} is for codebase {}, not {codebase}", need(flags, "null")?, rec["codebase"]));
    }
    // D3-13: a band is over as many valid null sessions as the run's protocol session count, so a
    // target set has a 20-session band and a 40-session band; print both and who uses which.
    let (workload, targets) = (need(flags, "workload")?, read_targets(flags)?);
    let b20 = null_band(&rec, workload, &targets, 20)?;
    let b40 = null_band(&rec, workload, &targets, 40).ok();
    let show = |b: &r4_referee::verdicts::Band| json!({"b_targets": b.b_targets, "b_workload": b.b_workload, "T": b.t()});
    let uses = |k: RunKind| k.band_sessions(b20.target_cases);
    let own = uses(RunKind::Confirm).unwrap_or(0);
    eprintln!(
        "nullband: {} target case{}: confirm, calibration and screen use the first {own} valid null sessions; \
         proposal and crosscheck use the first 20 (the null has {} valid{})",
        b20.target_cases,
        if b20.target_cases == 1 { "" } else { "s" },
        b20.sessions_valid,
        if b40.is_none() { ": too few for a 40-session band" } else { "" }
    );
    println!(
        "{}",
        json!({
            "target_cases": b20.target_cases, "null_sessions_valid": b20.sessions_valid,
            "bands": {"20": show(&b20), "40": b40.as_ref().map(show)},
            "band_sessions": {
                "confirm": uses(RunKind::Confirm), "calibration": uses(RunKind::Calibration), "screen": uses(RunKind::Screen),
                "proposal": uses(RunKind::Proposal), "crosscheck": uses(RunKind::Crosscheck),
            },
        })
    );
    Ok(0)
}

fn cmd_report(flags: &BTreeMap<String, String>, pos: &[String]) -> Result<i32, String> {
    allow(flags, &["ledger"])?;
    let [id] = pos else { return Err("report takes one ledger id".into()) };
    print!("{}", report(&find(&ledger_path(flags)?, id)?));
    Ok(0)
}

fn cmd_ledger_append(flags: &BTreeMap<String, String>) -> Result<i32, String> {
    allow(flags, &["kind", "body-file", "ledger"])?;
    let kind = need(flags, "kind")?;
    // DECISIONS R8, R19: only non-measurement kinds are hand-appended; test.sh checks this message
    // with a kind that is no kind at all (`probe` is a run kind in round 3, refused here like `null`).
    if kind != "tests" && kind != "profile" {
        return Err(format!(
            "ledger-append: only --kind tests or --kind profile is accepted (got {kind}); run records are written by `r3 run`"
        ));
    }
    let f = need(flags, "body-file")?;
    let text = std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))?;
    let body: Value = serde_json::from_str(&text).map_err(|e| format!("{f}: not JSON: {e}"))?;
    println!("{}", ledger::append(&ledger_path(flags)?, kind, body)?);
    Ok(0)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let r = match args.split_first() {
        Some((cmd, rest)) => parse(rest).and_then(|(flags, pos)| match cmd.as_str() {
            "run" | "quiet-wait" | "nullband" | "ledger-append" | "choose-core" if !pos.is_empty() => Err(format!("unexpected argument {}", pos[0])),
            "run" => cmd_run(&flags),
            "quiet-wait" => cmd_quiet_wait(&flags),
            "nullband" => cmd_nullband(&flags),
            "choose-core" => cmd_choose_core(),
            "ledger-append" => cmd_ledger_append(&flags),
            "report" => cmd_report(&flags, &pos),
            _ => Err(USAGE.into()),
        }),
        None => Err(USAGE.into()),
    };
    match r {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            eprintln!("r3: {e}");
            std::process::exit(1);
        }
    }
}
