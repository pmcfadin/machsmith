//! A run (spec 6.2-6.7): lock, refusals, quiet wait, sessions with rejection and replacement,
//! verdicts, and exactly one ledger record whatever happens after the lock is taken.

use crate::host::{choose_core, quiet_wait, snapshot, Probe, QUIET_HOLD, QUIET_MAX_LOAD};
use crate::ledger;
use crate::codebase::is_commit;
use crate::session::{
    fresh_nonce, probe_out_path, read_probe_out, run_session, session_seed, sha256_file, Arm, SessionInput, SessionOutcome,
    SessionRecord, CRITERION_ARGS, PERF_EVENTS, SESSION_TIMEOUT,
};
use crate::verdicts::{null_fields, probe_fields, ratio_maps, sessions_for_target_cases, target_case_count, verdict_fields, Band};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{File, OpenOptions};
use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

pub use crate::verdicts::null_band;

/// Round 3 spec section 6 and DECISIONS D3-4. Confirmation and calibration counts depend on the
/// target-set size: `verdicts::sessions_for_target_cases`.
pub const NULL_SESSIONS: u32 = crate::verdicts::SESSIONS_SMALL_SET;
pub const SCREEN_SESSIONS: u32 = 5;
pub const PROBE_SESSIONS: u32 = 5;
pub const CROSSCHECK_SESSIONS: u32 = 10;
pub const PROPOSAL_SESSIONS: u32 = 20;
pub const MAX_SESSION_REPLACEMENTS: u32 = 3;
pub const MAX_CONFIRM_TRIES: u32 = 3;
pub use crate::verdicts::NULL_BAND_MAX;
pub const NULL_MAX_AGE_DAYS: u64 = 7;
const LOCK_GRACE: Duration = Duration::from_secs(5);
/// The only datasets root a non-test CQLite run accepts: round 3's own copy, fetched at the base
/// (D3-14). round4/codebases.json names the same path; env.sh and preflight.sh read it from there. Other
/// codebases have no such variable: they get the `env` of codebases.json and nothing else.
pub const DATASETS_ROOT_VAR: &str = "CQLITE_DATASETS_ROOT";
pub const CQLITE: &str = "cqlite";
pub const DATASETS_ROOT: &str = "/home/dev/projects/machsmith/work/cqlite-datasets-r3";
pub const QUIET_TIMEOUT: Duration = Duration::from_secs(12 * 3600);

/// Raised by the CLI's SIGINT/SIGTERM handlers; the run kills the running arm and records `aborted`.
pub static ABORT: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunKind {
    Null,
    Calibration,
    Screen,
    Confirm,
    Crosscheck,
    Proposal,
    /// round 3 spec section 8: a 5-session run of an instrumented branch; counters and ratios,
    /// never a verdict
    Probe,
}

impl RunKind {
    pub fn as_str(self) -> &'static str {
        match self {
            RunKind::Null => "null",
            RunKind::Calibration => "calibration",
            RunKind::Screen => "screen",
            RunKind::Confirm => "confirm",
            RunKind::Crosscheck => "crosscheck",
            RunKind::Proposal => "proposal",
            RunKind::Probe => "probe",
        }
    }

    pub fn parse(s: &str) -> Option<RunKind> {
        [RunKind::Null, RunKind::Calibration, RunKind::Screen, RunKind::Confirm, RunKind::Crosscheck, RunKind::Proposal, RunKind::Probe]
            .into_iter()
            .find(|k| k.as_str() == s)
    }

    /// How many leading valid null sessions the band of a run of this kind uses (D3-13): as many
    /// as the run's protocol session count. A confirmation or calibration: 40 or 20 by its
    /// target-set size. A proposal sizing run: 20 on any target set. A cross-check (10 sessions,
    /// no verdict): 20, as in round 2. A screen (5 sessions, provisional): what its eventual
    /// confirmation would use. A null and a probe use no band.
    pub fn band_sessions(self, target_cases: usize) -> Option<u32> {
        match self {
            RunKind::Null | RunKind::Probe => None,
            RunKind::Confirm | RunKind::Calibration | RunKind::Screen => Some(sessions_for_target_cases(target_cases)),
            RunKind::Proposal => Some(PROPOSAL_SESSIONS),
            RunKind::Crosscheck => Some(crate::verdicts::SESSIONS_LARGE_SET),
        }
    }

    /// The protocol's session count (round 3 spec section 6, D3-4). A confirmation or calibration
    /// runs 40 sessions on 1 to 3 target cases and 20 on 4 or more, so its count is None until
    /// the target-set size is known. A proposal sizing run is 20 (round 2's R32, adopted by D3-5).
    pub fn protocol_sessions(self, target_cases: Option<usize>) -> Option<u32> {
        match self {
            RunKind::Null => Some(NULL_SESSIONS),
            RunKind::Screen => Some(SCREEN_SESSIONS),
            RunKind::Probe => Some(PROBE_SESSIONS),
            RunKind::Crosscheck => Some(CROSSCHECK_SESSIONS),
            RunKind::Proposal => Some(PROPOSAL_SESSIONS),
            RunKind::Calibration | RunKind::Confirm => target_cases.map(sessions_for_target_cases),
        }
    }
}

#[derive(Clone, Debug)]
pub struct RunSpec {
    pub kind: RunKind,
    /// a key of codebases.json; both arms' build manifests must name it
    pub codebase: String,
    pub workload: String,
    pub base: Arm,
    pub cand: Arm,
    /// valid sessions to collect; None = the protocol's count. A count that differs from the
    /// protocol's still runs, and the record says `protocol_deviation: true`.
    pub sessions: Option<u32>,
    pub targets: Vec<String>,
    pub rule: Option<String>,
    pub null_ref: Option<String>,
}

pub struct RunEnv {
    pub ledger: PathBuf,
    pub lock: PathBuf,
    /// per-session `s<attempt>/` directories go here
    pub scratch: PathBuf,
    pub probe: Arc<dyn Probe + Send + Sync>,
    /// false skips `quiet_wait` (tests and test mode only)
    pub quiet: bool,
    /// adds `"test_mode": true` to the record; allows missing build manifests and any datasets root
    pub test_mode: bool,
    /// the codebase's `env` from codebases.json, given to every bench process
    pub bench_env: BTreeMap<String, String>,
    /// the workload's `filter` from codebases.json (D3-17): Criterion's positional filter, given
    /// to every bench process of the run. No flag or environment variable sets it.
    pub case_filter: Option<String>,
    /// the working directory of every bench process: the codebase's `bench_cwd`, or its clone
    /// when it has none (the CLI never passes None; None inherits the caller's directory)
    pub bench_cwd: Option<PathBuf>,
    /// the codebase's `base_commit` from codebases.json. Outside test mode the base arm's manifest
    /// must name exactly this commit, and a codebase without one cannot be measured.
    pub base_commit: Option<String>,
}

fn take_lock(path: &std::path::Path) -> Result<File, String> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    let f = OpenOptions::new().create(true).truncate(false).write(true).open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    // A short grace period: a process forked elsewhere in this process may briefly hold a copy of
    // a just-closed lock fd until its exec (O_CLOEXEC). A real holder (another run) fails fast.
    let t = std::time::Instant::now();
    while unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        if t.elapsed() >= LOCK_GRACE {
            return Err(format!("{} is held by another run", path.display()));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok(f) // released when the File drops (or the process dies)
}

fn now_unix() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Why the null record cannot serve this run, if it cannot.
fn null_problem(spec: &RunSpec, env: &RunEnv, null: &Value, base_rustc: &Value) -> Option<String> {
    let id = null["id"].as_str().unwrap_or("?");
    if null["kind"] != "null" {
        return Some(format!("{id} is a {} record, not a null", null["kind"]));
    }
    if null["status"] != "OK" {
        return Some(format!("null {id} has status {}", null["status"]));
    }
    if null["codebase"].as_str() != Some(spec.codebase.as_str()) {
        return Some(format!("null {id} is for codebase {}, not {}", null["codebase"], spec.codebase));
    }
    if null["workload"].as_str() != Some(spec.workload.as_str()) {
        return Some(format!("null {id} is for workload {}, not {}", null["workload"], spec.workload));
    }
    // D3-17: a workload is the bench target restricted to its filter; a null under another
    // filter (or none) is a null of another workload
    if null["case_filter"].as_str() != env.case_filter.as_deref() {
        return Some(format!("null {id} was taken with case filter {}, this run's is {:?}", null["case_filter"], env.case_filter));
    }
    if null["protocol_deviation"] == true {
        return Some(format!("null {id} was run off protocol (protocol_deviation: true)"));
    }
    if null["test_mode"] == true && !env.test_mode {
        return Some(format!("null {id} is a test-mode record"));
    }
    if !env.test_mode && null["base"]["rev"]["rustc"] != *base_rustc {
        return Some(format!("null {id} was taken on a base built by {}, this run's base by {base_rustc}", null["base"]["rev"]["rustc"]));
    }
    let Some(at) = null["at"].as_str().and_then(ledger::parse_iso_utc) else {
        return Some(format!("null {id} has no readable `at`"));
    };
    let age = now_unix().saturating_sub(at);
    if age > NULL_MAX_AGE_DAYS * 86_400 {
        return Some(format!("null {id} is {:.1} days old (max {NULL_MAX_AGE_DAYS} days)", age as f64 / 86_400.0));
    }
    if null["base"]["sha256"].as_str() != Some(spec.base.sha256.as_str()) {
        return Some(format!("null {id} was taken on base sha256 {}, not {}", null["base"]["sha256"], spec.base.sha256));
    }
    None
}

/// Why `root` cannot serve as CQLite's dataset root, if it cannot: it must be a directory with
/// something in it (D3-14: round 3's own copy, fetched once at the base).
pub fn datasets_dir_problem(root: &std::path::Path) -> Option<String> {
    match std::fs::read_dir(root) {
        Err(e) => Some(format!("the dataset root {} is not a readable directory: {e}", root.display())),
        Ok(mut entries) => entries.next().is_none().then(|| format!("the dataset root {} is empty", root.display())),
    }
}

/// `<bin>.meta.json`, written by round3/build.sh (ruling R6).
pub fn manifest_path(bin: &std::path::Path) -> PathBuf {
    let mut s = bin.as_os_str().to_owned();
    s.push(".meta.json");
    PathBuf::from(s)
}

/// The arm's build manifest (null if absent in test mode), or the reason to refuse. A manifest
/// names the codebase and the 40-hex commit the binary was built from; one that names a codebase
/// other than `codebase` is refused in every mode, so both arms always come from the codebase
/// the run was asked for.
fn manifest(arm: &Arm, role: &str, spec: &RunSpec, env: &RunEnv) -> Result<Value, String> {
    let (codebase, test_mode) = (spec.codebase.as_str(), env.test_mode);
    let p = manifest_path(&arm.bin);
    let text = match std::fs::read_to_string(&p) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && test_mode => return Ok(Value::Null),
        Err(e) => return Err(format!("build manifest {}: {e}", p.display())),
    };
    let m: Value = serde_json::from_str(&text).map_err(|e| format!("build manifest {}: {e}", p.display()))?;
    if m["sha256"].as_str() != Some(arm.sha256.as_str()) {
        return Err(format!("build manifest {} has sha256 {}, but the binary's is {}", p.display(), m["sha256"], arm.sha256));
    }
    if m["script_test"] == true && !test_mode {
        return Err(format!("build manifest {} was written by a script self-test (script_test)", p.display()));
    }
    match m["codebase"].as_str() {
        Some(c) if c == codebase => {}
        Some(c) => return Err(format!("build manifest {} is for codebase {c}, not {codebase}", p.display())),
        None if test_mode => {}
        None => return Err(format!("build manifest {} names no codebase", p.display())),
    }
    if test_mode {
        return Ok(m);
    }
    let Some(commit) = m["commit"].as_str().filter(|c| is_commit(c)) else {
        return Err(format!("build manifest {} has no 40-hex commit", p.display()));
    };
    if m["bench"].as_str() != Some(spec.workload.as_str()) {
        return Err(format!("build manifest {} is for bench {}, not workload {}", p.display(), m["bench"].as_str().unwrap_or("?"), spec.workload));
    }
    // every kind compares against the base: the base arm is the codebase's recorded base commit
    if role == "base" {
        match env.base_commit.as_deref() {
            None => return Err(format!("codebase {codebase} has no base_commit in codebases.json; nothing can be measured against an unrecorded base")),
            Some(b) if !b.eq_ignore_ascii_case(commit) => {
                return Err(format!("build manifest {} is at commit {commit}, but the base_commit of {codebase} is {b}", p.display()));
            }
            Some(_) => {}
        }
    }
    Ok(m)
}

/// What `preflight` settled for a run that may go ahead.
struct Plan {
    null: Option<Value>,
    /// the null band for this run's target set; None for a null run and for a probe
    band: Option<Band>,
    /// valid sessions to collect
    sessions: u32,
}

/// Writes `target_cases`, `sessions_protocol`, `sessions_requested` and `protocol_deviation` into
/// `rec` (null where the target-set size is not known yet) and returns the session count to run.
fn stamp_counts(spec: &RunSpec, target_cases: Option<usize>, rec: &mut Map<String, Value>) -> Option<u32> {
    let protocol = spec.kind.protocol_sessions(target_cases);
    let sessions = spec.sessions.or(protocol);
    rec.insert("target_cases".into(), json!(target_cases));
    rec.insert("sessions_protocol".into(), json!(protocol));
    rec.insert("sessions_requested".into(), json!(sessions));
    let deviation = match (sessions, protocol) {
        (Some(s), Some(p)) => json!(s != p),
        _ => Value::Null,
    };
    rec.insert("protocol_deviation".into(), deviation);
    sessions
}

/// Checks made before any session; records the build manifests in `rec` as `base.rev` and
/// `cand.rev`, and the target-set size and session counts. Ok(Err(reason)) means refuse;
/// Ok(Ok(plan)) proceeds.
fn preflight(spec: &RunSpec, env: &RunEnv, rec: &mut Map<String, Value>) -> Result<Result<Plan, String>, String> {
    // a named target set has a size now; "the whole workload" has one once the null is read
    let named = (!spec.targets.is_empty()).then(|| target_case_count(&spec.targets, 0));
    stamp_counts(spec, named, rec);
    if spec.sessions == Some(0) {
        return Ok(Err("sessions must be at least 1".into()));
    }
    for (role, a) in [("base", &spec.base), ("cand", &spec.cand)] {
        match sha256_file(&a.bin) {
            Ok(s) if s == a.sha256 => {}
            Ok(s) => return Ok(Err(format!("{} sha256 is {s}, not the given {}", a.bin.display(), a.sha256))),
            Err(e) => return Ok(Err(e)),
        }
        match manifest(a, role, spec, env) {
            Ok(m) => {
                rec[role]["rev"] = m;
            }
            Err(e) => return Ok(Err(e)),
        }
    }
    if let Some(d) = env.bench_cwd.as_deref().filter(|d| !d.is_dir()) {
        return Ok(Err(format!("bench_cwd {} does not exist", d.display())));
    }
    let root = env.bench_env.get(DATASETS_ROOT_VAR).map(|s| s.as_str());
    if !env.test_mode && spec.codebase == CQLITE {
        if root != Some(DATASETS_ROOT) {
            return Ok(Err(format!("{DATASETS_ROOT_VAR} is {root:?}; a {CQLITE} run needs {DATASETS_ROOT}")));
        }
        if let Some(p) = datasets_dir_problem(std::path::Path::new(DATASETS_ROOT)) {
            return Ok(Err(p));
        }
    }
    if !env.test_mode {
        // both arms are built the same way, by the same compiler
        for k in ["features", "rustc"] {
            let (b, c) = (&rec["base"]["rev"][k], &rec["cand"]["rev"][k]);
            if b != c {
                return Ok(Err(format!("the arms' build manifests differ in {k}: base {b}, cand {c}")));
            }
        }
    }
    if spec.kind == RunKind::Null {
        if spec.base.sha256 != spec.cand.sha256 {
            return Ok(Err("a null run needs byte-identical arms (sha256 differs)".into()));
        }
        let canon = |p: &PathBuf| std::fs::canonicalize(p).unwrap_or_else(|_| p.clone());
        if canon(&spec.base.bin) == canon(&spec.cand.bin) {
            return Ok(Err("a null run needs the two arms at different paths".into()));
        }
        if !spec.targets.is_empty() {
            return Ok(Err("a null run takes no targets (nullband recomputes any target set)".into()));
        }
        return Ok(Ok(Plan { null: None, band: None, sessions: stamp_counts(spec, None, rec).unwrap_or(NULL_SESSIONS) }));
    }
    if spec.base.sha256 == spec.cand.sha256 {
        return Ok(Err(format!("base and cand have the same sha256 {}", spec.base.sha256)));
    }
    let Some(nid) = &spec.null_ref else {
        if spec.kind == RunKind::Probe {
            // a probe issues no verdict, so it needs no band and no null
            return Ok(Ok(Plan { null: None, band: None, sessions: stamp_counts(spec, named, rec).unwrap_or(PROBE_SESSIONS) }));
        }
        return Ok(Err(format!("a {} run needs --null", spec.kind.as_str())));
    };
    let Some(null) = ledger::read_all(&env.ledger)?.into_iter().find(|r| r["id"].as_str() == Some(nid.as_str())) else {
        return Ok(Err(format!("null {nid} is not in the ledger")));
    };
    let base_rustc = rec["base"]["rev"]["rustc"].clone();
    if let Some(p) = null_problem(spec, env, &null, &base_rustc) {
        return Ok(Err(p));
    }
    let workload_cases = null["cases"].as_array().map_or(0, |a| a.len());
    if workload_cases == 0 {
        return Ok(Err(format!("null {nid} has no case list")));
    }
    let target_cases = target_case_count(&spec.targets, workload_cases);
    let Some(sessions) = stamp_counts(spec, Some(target_cases), rec) else {
        return Ok(Err("no session count".into()));
    };
    if spec.kind == RunKind::Probe {
        // no band, but the targets must still be cases of the workload
        let known: BTreeSet<&str> = null["cases"].as_array().into_iter().flatten().filter_map(|v| v.as_str()).collect();
        if let Some(t) = spec.targets.iter().find(|t| !known.contains(t.as_str())) {
            return Ok(Err(format!("target {t} is not a case of null {nid}")));
        }
        return Ok(Ok(Plan { null: Some(null), band: None, sessions }));
    }
    // D3-13: the band comes from as many valid null sessions as this kind's protocol session
    // count; a null with fewer cannot back this run, whatever --sessions says
    let Some(band_sessions) = spec.kind.band_sessions(target_cases) else {
        return Ok(Err(format!("a {} run has no band", spec.kind.as_str())));
    };
    let band = match null_band(&null, &spec.workload, &spec.targets, band_sessions) {
        Ok(b) => b,
        Err(e) => return Ok(Err(e)),
    };
    rec.insert("band_sessions".into(), json!(band.sessions_used));
    Ok(Ok(Plan { null: Some(null), band: Some(band), sessions }))
}

fn header(spec: &RunSpec, env: &RunEnv) -> Map<String, Value> {
    let mut m = Map::new();
    if env.test_mode {
        m.insert("test_mode".into(), json!(true));
    }
    if matches!(spec.kind, RunKind::Screen | RunKind::Probe) {
        m.insert("provisional".into(), json!(true));
    }
    m.insert("codebase".into(), json!(spec.codebase));
    m.insert("workload".into(), json!(spec.workload));
    m.insert("case_filter".into(), json!(env.case_filter));
    m.insert("bench_cwd".into(), json!(env.bench_cwd));
    m.insert("invoked_cwd".into(), json!(std::env::current_dir().ok()));
    m.insert("lock".into(), json!(env.lock));
    m.insert("base".into(), json!(spec.base));
    m.insert("cand".into(), json!(spec.cand));
    m.insert("rule".into(), json!(spec.rule));
    m.insert("null_ref".into(), json!(spec.null_ref));
    m.insert("targets".into(), json!(spec.targets));
    m.insert("criterion_args".into(), json!(CRITERION_ARGS));
    m.insert("perf_events".into(), json!(PERF_EVENTS));
    m.insert("bench_env".into(), json!(env.bench_env));
    m.insert("datasets_root".into(), json!(env.bench_env.get(DATASETS_ROOT_VAR)));
    m.insert("session_timeout_s".into(), json!(SESSION_TIMEOUT.as_secs()));
    m.insert("max_session_replacements".into(), json!(MAX_SESSION_REPLACEMENTS));
    m.insert("quiet_wait_skipped".into(), json!(!env.quiet));
    m.insert("scratch".into(), json!(env.scratch));
    m
}

/// Mutable run state, kept outside `measure` so a panic or error still records what was done.
struct State {
    rec: Map<String, Value>,
    sessions: Vec<SessionRecord>,
    completed: u32,
    rejected: u32,
    /// kind `probe`: per valid session, what each arm's process left in its `R3_PROBE_OUT` file
    probe_counters: Vec<Value>,
}

/// `<scratch>/progress.json`, rewritten (atomically) after every session, for operators watching
/// a long run. Advisory only; the ledger record is the result.
fn write_progress(env: &RunEnv, spec: &RunSpec, sessions: u32, st: &State) {
    let v = json!({
        "kind": spec.kind.as_str(), "sessions_requested": sessions,
        "sessions_completed": st.completed, "sessions_rejected": st.rejected,
        "attempts": st.sessions.len(), "at_unix": now_unix(),
    });
    let tmp = env.scratch.join("progress.json.tmp");
    if std::fs::write(&tmp, v.to_string()).is_ok() {
        let _ = std::fs::rename(&tmp, env.scratch.join("progress.json"));
    }
}

enum End {
    Complete,
    NullMismatch(String),
    NoiseGate(String),
    Aborted,
}

fn measure(spec: &RunSpec, env: &RunEnv, plan: &Plan, st: &mut State) -> Result<End, String> {
    let null = plan.null.as_ref();
    let probing = spec.kind == RunKind::Probe;
    let probe: &dyn Probe = &*env.probe;
    if env.quiet {
        let mut sleep = |d: Duration| {
            let mut left = d;
            while !left.is_zero() && !ABORT.load(Ordering::SeqCst) {
                let step = left.min(Duration::from_millis(200));
                std::thread::sleep(step);
                left -= step;
            }
        };
        let r = quiet_wait(probe, QUIET_HOLD, QUIET_MAX_LOAD, QUIET_TIMEOUT, &mut sleep);
        if ABORT.load(Ordering::SeqCst) {
            return Ok(End::Aborted);
        }
        match r {
            Ok(s) => {
                st.rec.insert("quiet_wait".into(), json!(s));
            }
            Err(e) => return Ok(End::NoiseGate(format!("quiet-host precondition: {e}"))),
        }
    }
    let core = choose_core(probe);
    st.rec.insert("host_start".into(), json!(snapshot(probe, Some(core))));
    st.rec.insert("core".into(), json!(core));
    if !env.test_mode {
        // keep r3 and its monitor thread off the measuring core and its SMT sibling; children
        // pin themselves with `taskset -c <core>`
        if let Err(e) = keep_off_core(core) {
            st.rec.insert("r3_affinity_error".into(), json!(e));
        }
    }
    let nonce = fresh_nonce();
    st.rec.insert("nonce".into(), json!(format!("{nonce:#018x}")));

    let mut expected: BTreeSet<String> = spec.targets.iter().cloned().collect();
    let mut attempt = 0u32;
    while st.completed < plan.sessions {
        if ABORT.load(Ordering::SeqCst) {
            return Ok(End::Aborted);
        }
        let seed = session_seed(st.completed, st.rejected, nonce);
        let inp = SessionInput {
            attempt,
            index: st.completed,
            replacements: st.rejected,
            seed,
            core,
            base: &spec.base,
            cand: &spec.cand,
            dir: env.scratch.join(format!("s{attempt}")),
            expected: &expected,
            bench_env: &env.bench_env,
            case_filter: env.case_filter.as_deref(),
            bench_cwd: env.bench_cwd.as_deref(),
            probe_out: probing,
            probe: env.probe.clone(),
            abort: &ABORT,
            timeout: SESSION_TIMEOUT,
        };
        attempt += 1;
        let rec = match run_session(&inp)? {
            SessionOutcome::Aborted => return Ok(End::Aborted),
            SessionOutcome::Done(r) => r,
        };
        let rejected = rec.rejection.is_some();
        if !rejected && st.completed == 0 {
            expected.extend(rec.cases.keys().cloned());
        }
        if probing && !rejected {
            let dir = env.scratch.join(format!("s{}", rec.attempt));
            st.probe_counters.push(json!({
                "index": rec.index, "attempt": rec.attempt,
                "base": read_probe_out(&probe_out_path(&dir, "base")),
                "cand": read_probe_out(&probe_out_path(&dir, "cand")),
            }));
        }
        st.sessions.push(rec);
        if rejected {
            st.rejected += 1;
        } else {
            st.completed += 1;
        }
        write_progress(env, spec, plan.sessions, st);
        if st.rejected > MAX_SESSION_REPLACEMENTS {
            return Ok(End::NoiseGate(format!("{} sessions rejected (max {MAX_SESSION_REPLACEMENTS} replaced)", st.rejected)));
        }
    }

    let stored = serde_json::to_value(&st.sessions).map_err(|e| e.to_string())?;
    let maps = ratio_maps(&stored);
    let cases: Vec<String> = expected.into_iter().collect();
    st.rec.insert("cases".into(), json!(cases));
    if st.rec.get("target_cases").map_or(true, |v| v.is_null()) {
        // no targets and no null to size the workload from: the whole workload, as measured
        st.rec.insert("target_cases".into(), json!(target_case_count(&spec.targets, cases.len())));
    }
    if let Some(n) = null {
        // b must come from the same case set the verdict is on; otherwise issue no verdict
        let null_cases: BTreeSet<&str> = n["cases"].as_array().into_iter().flatten().filter_map(|v| v.as_str()).collect();
        let ours: BTreeSet<&str> = cases.iter().map(|s| s.as_str()).collect();
        st.rec.insert("null_cases_match".into(), json!(null_cases == ours));
        if null_cases != ours {
            st.rec.insert("null_cases".into(), json!(null_cases));
            return Ok(End::NullMismatch(format!(
                "null case set differs: only in null {:?}, only in this run {:?}",
                null_cases.difference(&ours).collect::<Vec<_>>(),
                ours.difference(&null_cases).collect::<Vec<_>>()
            )));
        }
    }
    let fields = match (spec.kind, &plan.band) {
        (RunKind::Null, _) => {
            let mut f = null_fields(&maps, &cases)?;
            // b_workload of a null record is over all its valid sessions
            f.insert("band_sessions".into(), json!(maps.len()));
            f
        }
        (RunKind::Probe, _) => {
            // round 3 spec sections 6 and 8: ratios and counters, never a verdict, b or T
            let mut f = probe_fields(&maps, &cases, &spec.targets)?;
            f.insert("probe_counters".into(), json!(st.probe_counters));
            f
        }
        (_, None) => return Err("no null band for a verdict run".into()),
        (_, Some(band)) => {
            let mut f = verdict_fields(&maps, &cases, &spec.targets, band.b_targets, band.b_workload)?;
            // spec 6.2: a cross-check can flag REGRESSION but never issues a verdict. D3-13: nor
            // does a confirmation, calibration or proposal sizing run at an off-protocol session
            // count; it keeps its intervals.
            let off_protocol = matches!(spec.kind, RunKind::Confirm | RunKind::Calibration | RunKind::Proposal)
                && st.rec.get("protocol_deviation") != Some(&json!(false));
            if spec.kind == RunKind::Crosscheck || off_protocol {
                let w = f["verdicts"]["workload"]["interval"].clone();
                let t = f["verdicts"]["targets"]["interval"].clone();
                f.remove("verdict");
                f.remove("verdicts");
                f.insert("workload_interval".into(), w);
                if off_protocol && !t.is_null() {
                    f.insert("target_interval".into(), t);
                }
            }
            f
        }
    };
    st.rec.extend(fields);
    Ok(End::Complete)
}

fn panic_text(p: &(dyn std::any::Any + Send)) -> String {
    p.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| p.downcast_ref::<String>().cloned()).unwrap_or_else(|| "panic".into())
}

/// Every CPU in `0..online` except `core` and its SMT sibling.
pub fn affinity_cpus(online: usize, core: usize) -> Vec<usize> {
    (0..online).filter(|&c| c != core && c != core + crate::host::SIBLING_OFFSET).collect()
}

fn keep_off_core(core: usize) -> Result<(), String> {
    let online = unsafe { libc::sysconf(libc::_SC_NPROCESSORS_ONLN) };
    if online <= 0 {
        return Err("sysconf(_SC_NPROCESSORS_ONLN) failed".into());
    }
    let cpus = affinity_cpus(online as usize, core);
    if cpus.is_empty() {
        return Err("no CPU left outside the measuring core".into());
    }
    let mut set: libc::cpu_set_t = unsafe { std::mem::zeroed() };
    for c in cpus {
        if c < libc::CPU_SETSIZE as usize {
            unsafe { libc::CPU_SET(c, &mut set) };
        }
    }
    let r = unsafe { libc::sched_setaffinity(0, std::mem::size_of::<libc::cpu_set_t>(), &set) };
    if r != 0 {
        return Err(format!("sched_setaffinity: {}", std::io::Error::last_os_error()));
    }
    Ok(())
}

/// Runs `spec` and appends exactly one ledger record; returns its id. `Err` only when the lock
/// cannot be taken, the ledger cannot be read or written, or (with no record) before the lock.
pub fn run(spec: &RunSpec, env: &RunEnv) -> Result<String, String> {
    if env.test_mode && ledger::is_real_ledger(&env.ledger) {
        return Err(format!("test mode is refused on the real ledger {}", env.ledger.display()));
    }
    let _lock = take_lock(&env.lock)?;
    let mut st = State { rec: header(spec, env), sessions: Vec::new(), completed: 0, rejected: 0, probe_counters: Vec::new() };
    let plan = match preflight(spec, env, &mut st.rec)? {
        Err(reason) => {
            st.rec.insert("status".into(), json!("refused"));
            st.rec.insert("reason".into(), json!(reason));
            st.rec.insert("sessions".into(), json!([]));
            st.rec.insert("sessions_completed".into(), json!(0));
            st.rec.insert("sessions_rejected".into(), json!(0));
            return ledger::append(&env.ledger, spec.kind.as_str(), Value::Object(st.rec));
        }
        Ok(n) => n,
    };
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| measure(spec, env, &plan, &mut st)));
    let (status, reason) = match outcome {
        Ok(Ok(End::Complete)) => ("OK", None),
        Ok(Ok(End::NoiseGate(r))) => ("NOISE_GATE_FAILED", Some(r)),
        Ok(Ok(End::NullMismatch(r))) => ("NULL_MISMATCH", Some(r)),
        Ok(Ok(End::Aborted)) => ("aborted", Some("signal".to_string())),
        Ok(Err(e)) => ("aborted", Some(format!("error: {e}"))),
        Err(p) => ("aborted", Some(format!("panic: {}", panic_text(&*p)))),
    };
    if status != "OK" {
        // no partial statistics on a run that did not finish
        for k in ["verdict", "verdicts", "results", "regressions", "intervals", "workload_interval", "target_interval", "probe_counters", "T", "T_workload", "b_targets", "b_workload", "b_workload_first20", "null_band_over_max", "band_sessions"] {
            st.rec.remove(k);
        }
    }
    st.rec.insert("status".into(), json!(status));
    st.rec.insert("reason".into(), json!(reason));
    st.rec.insert("sessions".into(), serde_json::to_value(&st.sessions).map_err(|e| e.to_string())?);
    st.rec.insert("sessions_completed".into(), json!(st.completed));
    st.rec.insert("sessions_rejected".into(), json!(st.rejected));
    ledger::append(&env.ledger, spec.kind.as_str(), Value::Object(st.rec))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_round_trip() {
        for k in ["null", "calibration", "screen", "confirm", "crosscheck", "proposal", "probe"] {
            assert_eq!(RunKind::parse(k).unwrap().as_str(), k);
        }
        assert!(RunKind::parse("x").is_none());
    }

    /// Plan "Protocol constants": null 40; confirmation and calibration 40 on 1 to 3 target
    /// cases and 20 on 4 or more; screen and probe 5; cross-check 10; proposal 20.
    #[test]
    fn protocol_session_counts() {
        for n in [None, Some(1), Some(3), Some(4), Some(46)] {
            assert_eq!(RunKind::Null.protocol_sessions(n), Some(40));
            assert_eq!(RunKind::Screen.protocol_sessions(n), Some(5));
            assert_eq!(RunKind::Probe.protocol_sessions(n), Some(5));
            assert_eq!(RunKind::Crosscheck.protocol_sessions(n), Some(10));
            assert_eq!(RunKind::Proposal.protocol_sessions(n), Some(20));
        }
        for kind in [RunKind::Confirm, RunKind::Calibration] {
            assert_eq!(kind.protocol_sessions(None), None, "unknown until the target set is sized");
            for (n, want) in [(1, 40), (2, 40), (3, 40), (4, 20), (5, 20), (46, 20)] {
                assert_eq!(kind.protocol_sessions(Some(n)), Some(want), "{kind:?} on {n} target cases");
            }
        }
    }

    /// D3-13: the band uses as many valid null sessions as the run's protocol session count.
    #[test]
    fn band_sessions_by_kind() {
        for n in [1, 3, 4, 46] {
            assert_eq!(RunKind::Null.band_sessions(n), None);
            assert_eq!(RunKind::Probe.band_sessions(n), None);
            assert_eq!(RunKind::Proposal.band_sessions(n), Some(20), "a proposal is 20 sessions on any target set");
            assert_eq!(RunKind::Crosscheck.band_sessions(n), Some(20));
            for kind in [RunKind::Confirm, RunKind::Calibration] {
                assert_eq!(kind.band_sessions(n), kind.protocol_sessions(Some(n)), "{kind:?} on {n}");
            }
            assert_eq!(RunKind::Screen.band_sessions(n), RunKind::Confirm.band_sessions(n), "a screen uses its confirmation's band");
        }
        assert_eq!((RunKind::Confirm.band_sessions(3), RunKind::Confirm.band_sessions(4)), (Some(40), Some(20)));
    }

    #[test]
    fn affinity_excludes_core_and_sibling_only() {
        let v = affinity_cpus(32, 5);
        assert_eq!(v.len(), 30);
        assert!(!v.contains(&5) && !v.contains(&21));
        assert!((0..32).filter(|c| *c != 5 && *c != 21).all(|c| v.contains(&c)));
    }

    #[test]
    fn lock_is_exclusive() {
        let d = std::env::temp_dir().join(format!("r3-lock-{}", std::process::id()));
        let p = d.join("l");
        let a = take_lock(&p).unwrap();
        assert!(take_lock(&p).is_err());
        drop(a);
        assert!(take_lock(&p).is_ok());
    }
}
