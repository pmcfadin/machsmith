//! Interval, null-band and verdict computation over stored session records (spec 6.2, 6.3, 6.5,
//! 6.6), and the markdown report. Everything here reads the session JSON exactly as it goes to
//! the ledger, so a verdict can always be recomputed from its record.

use crate::stats::{band_of, bootstrap_ci, set_interval, threshold, verdict, Interval};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

/// A completed null whose whole-workload band over all its valid sessions is above this counts as
/// a failed try (R20). D3-18: the band over all 40 sessions, not the first-20 band.
pub const NULL_BAND_MAX: f64 = 0.05;

/// perf-gate.json's per-case regression wall, reported as an extra column only.
pub const PERF_GATE: f64 = 1.10;

/// Per valid (unrejected) session: case id -> ratio.
pub fn ratio_maps(sessions: &Value) -> Vec<BTreeMap<String, f64>> {
    let empty = Vec::new();
    sessions
        .as_array()
        .unwrap_or(&empty)
        .iter()
        .filter(|s| s["rejection"].is_null())
        .map(|s| {
            s["cases"]
                .as_object()
                .map(|m| m.iter().filter_map(|(k, v)| Some((k.clone(), v["ratio"].as_f64()?))).collect())
                .unwrap_or_default()
        })
        .collect()
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default()
}

/// Valid sessions of a null run, and of a confirmation or calibration on 1 to 3 target cases
/// (round 3 spec section 6, DECISIONS D3-4).
pub const SESSIONS_SMALL_SET: u32 = 40;
/// Valid sessions of a confirmation or calibration on 4 or more target cases, and the number of
/// leading valid null sessions its band is computed from (D3-4).
pub const SESSIONS_LARGE_SET: u32 = 20;
/// The largest target set that counts as small.
pub const SMALL_SET_MAX_CASES: usize = 3;

/// D3-4: 40 sessions for 1 to 3 target cases, 20 for 4 or more: the session count of a
/// confirmation or calibration. Which null sessions a band uses is `RunKind::band_sessions`
/// (D3-13: as many as the run's protocol session count).
pub fn sessions_for_target_cases(target_cases: usize) -> u32 {
    if target_cases > SMALL_SET_MAX_CASES {
        SESSIONS_LARGE_SET
    } else {
        SESSIONS_SMALL_SET
    }
}

/// Size of a target set: its distinct cases, or the whole workload when no targets are named.
pub fn target_case_count(targets: &[String], workload_cases: usize) -> usize {
    if targets.is_empty() {
        return workload_cases;
    }
    targets.iter().collect::<std::collections::BTreeSet<_>>().len()
}

/// A null band and how it was computed.
#[derive(Clone, Debug, PartialEq)]
pub struct Band {
    /// `b` over the target cases, when targets are named
    pub b_targets: Option<f64>,
    /// `b` over the null's whole workload, from the same sessions
    pub b_workload: f64,
    pub target_cases: usize,
    /// leading valid null sessions used (20 or 40)
    pub sessions_used: usize,
    /// valid sessions the null has
    pub sessions_valid: usize,
}

impl Band {
    pub fn t(&self) -> f64 {
        t_of(self.b_targets, self.b_workload)
    }
}

/// The null band (spec 6.3) for a target set, from a null record's per-session per-case ratios:
/// `b` over `targets` if any and `b` over the null's whole workload, both from the null's first
/// `band_sessions` valid sessions. The caller takes that count from the run's protocol session
/// count (D3-13, `RunKind::band_sessions`), never from a flag. A null with fewer valid sessions
/// than that backs nothing: `Err`.
pub fn null_band(null_record: &Value, workload: &str, targets: &[String], band_sessions: u32) -> Result<Band, String> {
    let id = null_record["id"].as_str().unwrap_or("?");
    if null_record["workload"].as_str() != Some(workload) {
        return Err(format!("null {id} is for workload {}, not {workload}", null_record["workload"]));
    }
    let cases = strings(&null_record["cases"]);
    if cases.is_empty() {
        return Err(format!("null {id} has no case list"));
    }
    if let Some(t) = targets.iter().find(|t| !cases.contains(t)) {
        return Err(format!("target {t} is not a case of null {id}"));
    }
    let sessions = ratio_maps(&null_record["sessions"]);
    let target_cases = target_case_count(targets, cases.len());
    let need = band_sessions as usize;
    if need == 0 || sessions.len() < need {
        return Err(format!(
            "null {id} has {} valid sessions; the band for this run needs {need} (D3-4, D3-13)",
            sessions.len()
        ));
    }
    let used = &sessions[..need];
    let bt = if targets.is_empty() { None } else { Some(band_of(&set_interval(used, targets)?)) };
    let bw = band_of(&set_interval(used, &cases)?);
    Ok(Band { b_targets: bt, b_workload: bw, target_cases, sessions_used: need, sessions_valid: sessions.len() })
}

/// `T = threshold(max(b_targets, b_workload))`.
pub fn t_of(bt: Option<f64>, bw: f64) -> f64 {
    threshold(bt.map_or(bw, |b| b.max(bw)))
}

pub fn case_intervals(sessions: &[BTreeMap<String, f64>], cases: &[String]) -> Result<BTreeMap<String, Interval>, String> {
    let mut out = BTreeMap::new();
    for c in cases {
        let r: Vec<f64> = sessions
            .iter()
            .enumerate()
            .map(|(i, s)| s.get(c).copied().ok_or_else(|| format!("session {i} lacks case {c}")))
            .collect::<Result<_, _>>()?;
        out.insert(c.clone(), bootstrap_ci(&r));
    }
    Ok(out)
}

/// Fields for a null record: per-case and workload intervals, its workload band and T over all
/// its valid sessions (as round 2), and `b_workload_first20`, the whole-workload band of its
/// first 20 valid sessions (null when it has fewer), recorded only: `null_band_over_max` is
/// decided by `b_workload` (D3-18). A verdict never reads these: `null_band`
/// recomputes the band for the verdict's own target set.
pub fn null_fields(sessions: &[BTreeMap<String, f64>], cases: &[String]) -> Result<Map<String, Value>, String> {
    let w = set_interval(sessions, cases)?;
    let bw = band_of(&w);
    let n20 = SESSIONS_LARGE_SET as usize;
    let b20 = if sessions.len() >= n20 { Some(band_of(&set_interval(&sessions[..n20], cases)?)) } else { None };
    let mut m = Map::new();
    m.insert("intervals".into(), json!({"cases": case_intervals(sessions, cases)?, "workload": w}));
    m.insert("b_workload".into(), json!(bw));
    m.insert("b_workload_first20".into(), json!(b20));
    m.insert("null_band_over_max".into(), json!(bw > NULL_BAND_MAX));
    m.insert("T_workload".into(), json!(threshold(bw)));
    Ok(m)
}

/// Fields for a probe record (round 3 spec sections 6 and 8): per-case ratios with intervals and
/// the target and workload intervals. No band, no T, no verdict, and so no REGRESSION flag.
pub fn probe_fields(sessions: &[BTreeMap<String, f64>], cases: &[String], targets: &[String]) -> Result<Map<String, Value>, String> {
    let mut results = Map::new();
    for (c, iv) in case_intervals(sessions, cases)? {
        results.insert(c, json!({"point": iv.point, "lo": iv.lo, "hi": iv.hi}));
    }
    let mut m = Map::new();
    m.insert("results".into(), Value::Object(results));
    if !targets.is_empty() {
        m.insert("target_interval".into(), json!(set_interval(sessions, targets)?));
    }
    m.insert("workload_interval".into(), json!(set_interval(sessions, cases)?));
    Ok(m)
}

/// Fields for a verdict run: b, T, the target and workload verdicts, the headline `verdict`
/// (targets if any, else workload), and per-case results with the REGRESSION and perf-gate flags.
pub fn verdict_fields(
    sessions: &[BTreeMap<String, f64>],
    cases: &[String],
    targets: &[String],
    bt: Option<f64>,
    bw: f64,
) -> Result<Map<String, Value>, String> {
    let t = t_of(bt, bw);
    let w = set_interval(sessions, cases)?;
    let wv = json!({"interval": w, "verdict": verdict(w, t)});
    let tv = if targets.is_empty() {
        Value::Null
    } else {
        let iv = set_interval(sessions, targets)?;
        json!({"interval": iv, "verdict": verdict(iv, t)})
    };
    let headline = if tv.is_null() { wv["verdict"].clone() } else { tv["verdict"].clone() };
    let mut results = Map::new();
    let mut regressions = Vec::new();
    for (c, iv) in case_intervals(sessions, cases)? {
        let reg = iv.lo > 1.0 + t;
        if reg {
            regressions.push(c.clone());
        }
        results.insert(
            c,
            json!({"point": iv.point, "lo": iv.lo, "hi": iv.hi, "REGRESSION": reg, "perf_gate_10pct": iv.point > PERF_GATE}),
        );
    }
    let mut m = Map::new();
    m.insert("b_targets".into(), json!(bt));
    m.insert("b_workload".into(), json!(bw));
    m.insert("T".into(), json!(t));
    m.insert("verdicts".into(), json!({"targets": tv, "workload": wv}));
    m.insert("verdict".into(), headline);
    m.insert("results".into(), Value::Object(results));
    m.insert("regressions".into(), json!(regressions));
    Ok(m)
}

fn num(v: &Value) -> String {
    v.as_f64().map_or("-".into(), |x| format!("{x:.4}"))
}

fn iv_text(v: &Value) -> String {
    if v.is_null() {
        return "-".into();
    }
    format!("{} [{}, {}]", num(&v["point"]), num(&v["lo"]), num(&v["hi"]))
}

/// A short markdown summary of one record.
pub fn report(r: &Value) -> String {
    let s = |k: &str| r[k].as_str().unwrap_or("-").to_string();
    let mut o = format!("# {} {} — {}\n\n", s("id"), s("kind"), s("status"));
    o += &format!("- codebase: {}\n- workload: {}\n- at: {}\n", s("codebase"), s("workload"), s("at"));
    if r["test_mode"] == true {
        o += "- **test mode** (not a result)\n";
    }
    if r["kind"] == "probe" {
        o += "- **probe** (counters and ratios only; no verdict, never a reported result)\n";
    } else if r["provisional"] == true {
        o += "- **provisional** (screening run; never a reported result)\n";
    }
    if r["protocol_deviation"] == true {
        o += &format!(
            "- **protocol deviation**: {} sessions requested, protocol is {}\n",
            r["sessions_requested"], r["sessions_protocol"]
        );
    }
    if !r["target_cases"].is_null() {
        o += &format!("- target cases: {}\n", r["target_cases"]);
    }
    if r["null_cases_match"] == false {
        o += "- **null case set differs** from this run's cases; no verdict\n";
    }
    if let Some(reason) = r["reason"].as_str() {
        o += &format!("- reason: {reason}\n");
    }
    o += &format!(
        "- sessions: {} valid of {} requested, {} rejected\n",
        r["sessions_completed"], r["sessions_requested"], r["sessions_rejected"]
    );
    let txt = |v: &Value| v.as_str().map_or(v.to_string(), String::from);
    o += &format!("- base sha256: {}\n- cand sha256: {}\n", txt(&r["base"]["sha256"]), txt(&r["cand"]["sha256"]));
    if !r["null_ref"].is_null() {
        o += &format!("- null: {}\n", txt(&r["null_ref"]));
    }
    if !r["band_sessions"].is_null() {
        o += &format!("- band from the first {} valid null sessions\n", r["band_sessions"]);
    }
    if r["kind"] != "probe" {
        o += &format!("- b_targets: {}, b_workload: {}, T: {}\n", num(&r["b_targets"]), num(&r["b_workload"]), num(&r["T"]));
    }
    if r["target_interval"].is_object() {
        o += &format!("- target interval (no verdict): {}\n", iv_text(&r["target_interval"]));
    }
    let v = &r["verdicts"];
    if v.is_object() {
        for k in ["targets", "workload"] {
            if !v[k].is_null() {
                o += &format!("- {k} verdict: **{}** {}\n", v[k]["verdict"].as_str().unwrap_or("-"), iv_text(&v[k]["interval"]));
            }
        }
    }
    if r["workload_interval"].is_object() {
        o += &format!("- workload interval (no verdict): {}\n", iv_text(&r["workload_interval"]));
    }
    if let Some(res) = r["results"].as_object() {
        o += "\n| case | ratio | lo | hi | REGRESSION | perf_gate_10pct |\n|---|---|---|---|---|---|\n";
        for (c, x) in res {
            let flag = |k: &str| if x[k] == true { k.to_string() } else { String::new() };
            o += &format!("| {c} | {} | {} | {} | {} | {} |\n", num(&x["point"]), num(&x["lo"]), num(&x["hi"]), flag("REGRESSION"), flag("perf_gate_10pct"));
        }
    } else if let Some(cs) = r["intervals"]["cases"].as_object() {
        o += &format!("- workload interval: {}\n", iv_text(&r["intervals"]["workload"]));
        o += "\n| case | ratio | lo | hi |\n|---|---|---|---|\n";
        for (c, x) in cs {
            o += &format!("| {c} | {} | {} | {} |\n", num(&x["point"]), num(&x["lo"]), num(&x["hi"]));
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sessions(n: usize, a: f64, b: f64) -> Vec<BTreeMap<String, f64>> {
        (0..n).map(|i| BTreeMap::from([("a".into(), a + i as f64 * 1e-4), ("b".into(), b)])).collect()
    }

    #[test]
    fn regression_flag_uses_lo_above_one_plus_t() {
        let cases = vec!["a".to_string(), "b".to_string()];
        let m = verdict_fields(&sessions(8, 1.0, 1.06), &cases, &[], None, 0.01).unwrap();
        assert_eq!(m["T"], 0.05);
        assert_eq!(m["results"]["b"]["REGRESSION"], true);
        assert_eq!(m["results"]["b"]["perf_gate_10pct"], false);
        assert_eq!(m["results"]["a"]["REGRESSION"], false);
        assert_eq!(m["verdicts"]["targets"], Value::Null);
    }

    #[test]
    fn session_count_by_target_set_size() {
        for (n, want) in [(1, 40), (2, 40), (3, 40), (4, 20), (5, 20), (46, 20)] {
            assert_eq!(sessions_for_target_cases(n), want, "{n} target cases");
        }
        let t = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(target_case_count(&[], 7), 7, "no targets = the whole workload");
        assert_eq!(target_case_count(&t(&["a", "b", "a"]), 7), 2);
    }

    #[test]
    fn null_fields_report_the_first_20_band() {
        let cases = vec!["a".to_string(), "b".to_string()];
        let mut s = sessions(20, 1.0, 1.0);
        s.extend(sessions(20, 1.2, 1.2));
        let m = null_fields(&s, &cases).unwrap();
        let (b20, b40) = (m["b_workload_first20"].as_f64().unwrap(), m["b_workload"].as_f64().unwrap());
        assert!(b20 < 0.01 && b40 > 0.05, "{b20} {b40}");
        assert_eq!(null_fields(&s[..19], &cases).unwrap()["b_workload_first20"], Value::Null);
    }

    /// D3-18: a null counts against the cap when its whole-workload band over ALL its valid
    /// sessions is above 0.05; the first-20 band is recorded and does not count.
    #[test]
    fn null_cap_uses_the_band_over_all_sessions() {
        let cases = vec!["a".to_string(), "b".to_string()];
        // first 20 sessions far from 1 (band 0.08), all 40 centred near 1 (band under 0.05)
        let mut s = sessions(20, 1.08, 1.08);
        s.extend(sessions(20, 0.93, 0.93));
        let m = null_fields(&s, &cases).unwrap();
        let (b20, b40) = (m["b_workload_first20"].as_f64().unwrap(), m["b_workload"].as_f64().unwrap());
        assert!(b20 > NULL_BAND_MAX && b40 < NULL_BAND_MAX, "{b20} {b40}");
        assert_eq!(m["null_band_over_max"], false, "a wide first-20 band does not count");
        // the other way round: quiet first 20, wide over all 40
        let mut s = sessions(20, 1.0, 1.0);
        s.extend(sessions(20, 1.2, 1.2));
        let m = null_fields(&s, &cases).unwrap();
        assert!(m["b_workload_first20"].as_f64().unwrap() < NULL_BAND_MAX && m["b_workload"].as_f64().unwrap() > NULL_BAND_MAX);
        assert_eq!(m["null_band_over_max"], true);
    }

    #[test]
    fn probe_fields_carry_no_band_or_verdict() {
        let cases = vec!["a".to_string(), "b".to_string()];
        let m = probe_fields(&sessions(5, 1.0, 1.06), &cases, &["b".to_string()]).unwrap();
        assert_eq!(m.keys().map(|k| k.as_str()).collect::<Vec<_>>(), ["results", "target_interval", "workload_interval"]);
        assert_eq!(m["results"]["b"].as_object().unwrap().keys().map(|k| k.as_str()).collect::<Vec<_>>(), ["hi", "lo", "point"]);
        assert!((m["target_interval"]["point"].as_f64().unwrap() - 1.06).abs() < 1e-9);
        assert!(probe_fields(&sessions(5, 1.0, 1.0), &cases, &[]).unwrap().get("target_interval").is_none());
    }

    #[test]
    fn t_uses_larger_band() {
        assert_eq!(t_of(Some(0.04), 0.01), 0.08);
        assert_eq!(t_of(None, 0.03), 0.06);
        assert_eq!(t_of(Some(0.001), 0.001), 0.05);
    }

    #[test]
    fn ratio_maps_skip_rejected() {
        let s = json!([
            {"rejection": null, "cases": {"a": {"ratio": 1.0}}},
            {"rejection": {"Load": 4.0}, "cases": {"a": {"ratio": 9.0}}}
        ]);
        let m = ratio_maps(&s);
        assert_eq!(m.len(), 1);
        assert_eq!(m[0]["a"], 1.0);
    }
}
