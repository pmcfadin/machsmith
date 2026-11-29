//! `round3/codebases.json`: what the referee and the scripts know about each codebase. Anything
//! that differs between codebases (package, features, workloads, the bench's environment) is read
//! from this file, never compiled in. Keys this module does not name (`test`, `source_marker`)
//! are for the scripts and are ignored here.

use crate::ledger::MACHSMITH_DIR;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The real configuration, relative to `MACHSMITH_DIR`.
pub const CODEBASES_REL: &str = "round3/codebases.json";

#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
pub struct Codebase {
    /// the git clone, relative to the machsmith root
    pub clone: String,
    /// where build.sh and test.sh put worktrees, relative to the machsmith root
    pub worktrees: String,
    /// `cargo bench -p <package>`
    pub package: String,
    /// `--features <features>`; empty means the flag is not passed
    #[serde(default)]
    pub features: String,
    /// Criterion bench targets a run may name
    pub workloads: Vec<String>,
    /// exactly the variables a bench process is given on top of the inherited environment
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    /// the round 3 base commit (40 hex), or null until it is recorded
    #[serde(default)]
    pub base_commit: Option<String>,
    /// per workload, the Criterion regex that restricts it (D3-17). A workload is the bench
    /// target restricted to its filter; one without an entry is the whole bench target.
    #[serde(default)]
    pub filters: BTreeMap<String, String>,
    /// the working directory of every bench process, relative to the clone (arrow-rs's
    /// `metadata` opens data relative to `<clone>/parquet`); null = the referee's own
    #[serde(default)]
    pub bench_cwd: Option<String>,
}

/// Variables the referee itself sets on a bench process; a codebase's `env` may not name them.
pub const REFEREE_ENV: [&str; 3] = [crate::session::PROBE_OUT_VAR, "CRITERION_HOME", "R3_PAD"];

pub fn real_path() -> PathBuf {
    Path::new(MACHSMITH_DIR).join(CODEBASES_REL)
}

pub fn is_commit(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Every codebase in `path`, validated.
pub fn load(path: &Path) -> Result<BTreeMap<String, Codebase>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let all: BTreeMap<String, Codebase> = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    for (name, c) in &all {
        let bad = |what: &str| Err(format!("{}: codebase {name}: {what}", path.display()));
        if c.workloads.is_empty() {
            return bad("no workloads");
        }
        if c.clone.is_empty() || c.worktrees.is_empty() || c.package.is_empty() {
            return bad("clone, worktrees and package must not be empty");
        }
        if c.base_commit.as_deref().is_some_and(|b| !is_commit(b)) {
            return bad("base_commit is not 40 hex digits");
        }
        if c.env.keys().any(|k| k.is_empty() || k.contains('=')) {
            return bad("bad env variable name");
        }
        if let Some(w) = c.filters.keys().find(|w| !c.workloads.contains(w)) {
            return bad(&format!("filters names {w}, which is not one of its workloads"));
        }
        if c.filters.values().any(|f| f.is_empty()) {
            return bad("a filter is empty (leave the workload out of filters for no filter)");
        }
        if let Some(d) = &c.bench_cwd {
            let p = Path::new(d);
            if d.is_empty() || p.is_absolute() || p.components().any(|x| !matches!(x, std::path::Component::Normal(_))) {
                return bad("bench_cwd must be a relative path inside the clone, without `..`");
            }
        }
        if let Some(k) = c.env.keys().find(|k| REFEREE_ENV.contains(&k.as_str())) {
            return bad(&format!("env sets {k}, which the referee sets on every bench process"));
        }
    }
    Ok(all)
}

/// The codebase `name`, or an error that lists the known ones.
pub fn get(path: &Path, name: &str) -> Result<Codebase, String> {
    let mut all = load(path)?;
    let known: Vec<String> = all.keys().cloned().collect();
    all.remove(name).ok_or_else(|| format!("unknown codebase {name}; {} has {known:?}", path.display()))
}

impl Codebase {
    /// The case filter of `workload`, if it has one.
    pub fn filter(&self, workload: &str) -> Option<&str> {
        self.filters.get(workload).map(|s| s.as_str())
    }

    /// The clone as an absolute path: `<machsmith root>/<clone>`.
    pub fn clone_abs(&self) -> PathBuf {
        Path::new(MACHSMITH_DIR).join(&self.clone)
    }

    /// `bench_cwd` as an absolute path: `<machsmith root>/<clone>/<bench_cwd>`.
    pub fn bench_cwd_abs(&self) -> Option<PathBuf> {
        self.bench_cwd.as_ref().map(|d| self.clone_abs().join(d))
    }

    /// Where every bench process of this codebase runs: `bench_cwd` when it has one, else the
    /// clone itself. Never the directory `r3` happened to be started in.
    pub fn effective_bench_cwd(&self) -> PathBuf {
        self.bench_cwd_abs().unwrap_or_else(|| self.clone_abs())
    }

    /// Err unless `workload` is one of this codebase's bench targets.
    pub fn require_workload(&self, name: &str, workload: &str) -> Result<(), String> {
        if self.workloads.iter().any(|w| w == workload) {
            return Ok(());
        }
        Err(format!("workload {workload} is not a workload of codebase {name} (it has {:?})", self.workloads))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str, text: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("r3-codebase-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("codebases.json");
        std::fs::write(&p, text).unwrap();
        p
    }

    #[test]
    fn real_file_has_both_codebases() {
        let all = load(&real_path()).unwrap();
        assert_eq!(all.keys().map(|s| s.as_str()).collect::<Vec<_>>(), ["arrow-rs", "cqlite"]);
        let c = &all["cqlite"];
        assert_eq!((c.clone.as_str(), c.worktrees.as_str()), ("work/cqlite-r3", "work/cqlite-r3-wt"));
        assert_eq!((c.package.as_str(), c.features.as_str()), ("cqlite-core", "cli-helpers,bench-internals"));
        assert_eq!(c.workloads, ["read", "decode", "partition_lookup"]);
        assert_eq!(c.env, BTreeMap::from([("CQLITE_DATASETS_ROOT".to_string(), crate::run::DATASETS_ROOT.to_string())]));
        // Task 6 records it; until then it is null
        assert!(c.base_commit.as_deref().map_or(true, is_commit));
        assert_eq!(c.effective_bench_cwd(), Path::new("/home/dev/projects/machsmith/work/cqlite-r3"), "no bench_cwd: the clone");
        assert_eq!(all["arrow-rs"].effective_bench_cwd(), Path::new("/home/dev/projects/machsmith/work/arrow-rs-r3/parquet"));
        let a = &all["arrow-rs"];
        assert_eq!((a.clone.as_str(), a.worktrees.as_str()), ("work/arrow-rs-r3", "work/arrow-rs-r3-wt"));
        assert_eq!(a.package, "parquet");
        assert_eq!(a.workloads, ["arrow_reader", "arrow_writer", "metadata"]);
        assert_eq!(a.base_commit.as_deref(), Some("f90e061326bd821a7af09281d9e92de6f3b603d9"));
    }

    /// D3-17's filters and the arrow-rs bench directory, as approved.
    #[test]
    fn real_file_has_the_approved_filters_and_cwd() {
        let all = load(&real_path()).unwrap();
        let a = &all["arrow-rs"];
        assert_eq!(a.filter("arrow_reader"), Some(r"^arrow_array_reader/(Int32Array|BooleanArray|StringArray|FixedLenByteArray\(2\)|struct/Int32Array|ListArray/StringList)/"));
        assert_eq!(a.filter("arrow_writer"), Some("/default$"));
        assert_eq!(a.filter("metadata"), None);
        assert_eq!(a.bench_cwd_abs(), Some(PathBuf::from("/home/dev/projects/machsmith/work/arrow-rs-r3/parquet")));
        let c = &all["cqlite"];
        assert!(c.filters.is_empty() && c.bench_cwd_abs().is_none());
        // D3-14: the round 3 dataset root, the same in the referee and the configuration
        assert_eq!(crate::run::DATASETS_ROOT, "/home/dev/projects/machsmith/work/cqlite-datasets-r3");
        assert_eq!(c.env["CQLITE_DATASETS_ROOT"], crate::run::DATASETS_ROOT);
    }

    #[test]
    fn filters_and_cwd_are_validated() {
        let base = |extra: &str| format!(r#"{{"x": {{"clone": "work/c", "worktrees": "w", "package": "p", "workloads": ["a", "b"], {extra}}}}}"#);
        let ok = get(&tmp("f-ok", &base(r#""filters": {"a": "^g/"}, "bench_cwd": "sub/dir""#)), "x").unwrap();
        assert_eq!((ok.filter("a"), ok.filter("b")), (Some("^g/"), None));
        assert_eq!(ok.bench_cwd_abs(), Some(Path::new(MACHSMITH_DIR).join("work/c/sub/dir")));
        assert!(load(&tmp("f-unknown", &base(r#""filters": {"zzz": "^g/"}"#))).unwrap_err().contains("zzz"));
        assert!(load(&tmp("f-empty", &base(r#""filters": {"a": ""}"#))).unwrap_err().contains("empty"));
        for bad in ["/abs", "../up", "a/../../b", ""] {
            let e = load(&tmp("cwd-bad", &base(&format!(r#""bench_cwd": "{bad}""#)))).unwrap_err();
            assert!(e.contains("bench_cwd"), "{bad}: {e}");
        }
    }

    #[test]
    fn workload_is_checked_against_its_codebase() {
        let p = real_path();
        let c = get(&p, "cqlite").unwrap();
        assert!(c.require_workload("cqlite", "decode").is_ok());
        let e = c.require_workload("cqlite", "arrow_reader").unwrap_err();
        assert!(e.contains("arrow_reader") && e.contains("cqlite"), "{e}");
        assert!(get(&p, "arrow-rs").unwrap().require_workload("arrow-rs", "read").is_err());
        let e = get(&p, "scylla").unwrap_err();
        assert!(e.contains("unknown codebase scylla") && e.contains("arrow-rs"), "{e}");
    }

    #[test]
    fn features_and_env_are_config_only() {
        // what Task 5 will do for arrow-rs: edit JSON, nothing else
        let p = tmp("cfg", r#"{"x": {"clone": "c", "worktrees": "w", "package": "p", "features": "a,b",
            "workloads": ["w1"], "env": {"K": "v"}, "base_commit": null, "test": {"mode": "command"}}}"#);
        let c = get(&p, "x").unwrap();
        assert_eq!(c.features, "a,b");
        assert_eq!(c.env["K"], "v");
    }

    #[test]
    fn bad_files_are_refused() {
        let base = |extra: &str| format!(r#"{{"x": {{"clone": "c", "worktrees": "w", "package": "p", {extra}}}}}"#);
        assert!(load(&tmp("nowl", &base(r#""workloads": []"#))).unwrap_err().contains("no workloads"));
        assert!(load(&tmp("commit", &base(r#""workloads": ["a"], "base_commit": "f90e06""#))).unwrap_err().contains("40 hex"));
        assert!(load(&tmp("env", &base(r#""workloads": ["a"], "env": {"A=B": "1"}"#))).unwrap_err().contains("env"));
        // variables the referee sets on every bench process are not the configuration's to set
        for k in ["R3_PROBE_OUT", "CRITERION_HOME", "R3_PAD"] {
            let e = load(&tmp("owned", &base(&format!(r#""workloads": ["a"], "env": {{"{k}": "x"}}"#)))).unwrap_err();
            assert!(e.contains(k) && e.contains("referee"), "{e}");
        }
        assert!(load(&tmp("json", "[")).is_err());
        assert!(load(Path::new("/nonexistent/codebases.json")).is_err());
    }
}
