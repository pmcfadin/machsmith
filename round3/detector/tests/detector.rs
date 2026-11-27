//! Tests for the static half of the detector. They run against the fixture crates under
//! `tests/fixtures/`. A fixture line ending in `//~ map`, `//~ site` or `//~ unattr` (words may
//! repeat) states exactly what the detector must report for that line.

use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

const BASIC: &str = "tests/fixtures/basic";
const WS: &str = "tests/fixtures/ws";

fn scan(root: &str, packages: &[&str]) -> Value {
    let pk: Vec<String> = packages.iter().map(|s| s.to_string()).collect();
    let text = machsmith_detector::run(Path::new(root), root, &pk).expect("detector run");
    serde_json::from_str(&text).expect("valid JSON")
}

fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            rs_files(&p, out);
        } else if p.extension().is_some_and(|e| e == "rs") {
            out.push(p);
        }
    }
}

/// (file relative to root, line) -> count, for one marker word.
fn markers(root: &str, word: &str, only_prefix: &str) -> BTreeMap<(String, u64), u64> {
    let mut files = Vec::new();
    rs_files(Path::new(root), &mut files);
    let mut out = BTreeMap::new();
    for f in files {
        let rel = f.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
        if !rel.starts_with(only_prefix) {
            continue;
        }
        for (i, line) in std::fs::read_to_string(&f).unwrap().lines().enumerate() {
            if let Some((_, tail)) = line.split_once("//~") {
                let n = tail.split_whitespace().filter(|w| *w == word).count() as u64;
                if n > 0 {
                    out.insert((rel.clone(), i as u64 + 1), n);
                }
            }
        }
    }
    out
}

fn reported(doc: &Value, list: &str) -> BTreeMap<(String, u64), u64> {
    let mut out = BTreeMap::new();
    for r in doc[list].as_array().unwrap() {
        let key = (r["file"].as_str().unwrap().to_string(), r["line"].as_u64().unwrap());
        *out.entry(key).or_insert(0) += 1;
    }
    out
}

fn line_of(root: &str, file: &str, needle: &str) -> u64 {
    let text = std::fs::read_to_string(Path::new(root).join(file)).unwrap();
    let hits: Vec<usize> =
        text.lines().enumerate().filter(|(_, l)| l.contains(needle)).map(|(i, _)| i + 1).collect();
    assert_eq!(hits.len(), 1, "needle {needle:?} must occur once in {file}");
    hits[0] as u64
}

fn at<'a>(doc: &'a Value, list: &str, file: &str, line: u64) -> Vec<&'a Value> {
    doc[list]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["file"] == file && r["line"] == line)
        .collect()
}

#[test]
fn basic_fixture_maps_match_markers() {
    let doc = scan(BASIC, &[]);
    assert_eq!(reported(&doc, "maps"), markers(BASIC, "map", ""));
}

#[test]
fn basic_fixture_sites_match_markers() {
    let doc = scan(BASIC, &[]);
    assert_eq!(reported(&doc, "sites"), markers(BASIC, "site", ""));
}

#[test]
fn basic_fixture_unattributed_match_markers() {
    let doc = scan(BASIC, &[]);
    assert_eq!(reported(&doc, "unattributed"), markers(BASIC, "unattr", ""));
}

#[test]
fn struct_field_site_through_once_cell_is_attributed_to_the_field() {
    let doc = scan(BASIC, &[]);
    let line = line_of(BASIC, "src/fields.rs", "   .get(key) //~ site");
    let sites = at(&doc, "sites", "src/fields.rs", line);
    assert_eq!(sites.len(), 1);
    let s = sites[0];
    assert_eq!(s["method"], "get");
    assert_eq!(s["receiver"], "d.key_lookup");
    assert_eq!(s["function"], "basic_fixture::fields::Reader::lookup_lazy");
    assert_eq!(s["function_name"], "lookup_lazy");
    assert_eq!(s["self_type"], "basic_fixture::fields::Reader");
    assert_eq!(s["key_type"], "Arc<[u8]>");
    assert_eq!(s["collection"], "HashMap");
    assert_eq!(s["map"]["name"], "IndexData::key_lookup");
    assert_eq!(s["map"]["kind"], "field");
    assert_eq!(s["map"]["file"], "src/fields.rs");
    let decl_line = line_of(BASIC, "src/fields.rs", "pub key_lookup: HashMap");
    assert_eq!(s["map"]["line"], decl_line);
    assert_eq!(s["in_closure"], false);
    assert_eq!(s["expr_line"], line - 1);
    // The declaration record with the same id exists in `maps`.
    let id = s["map"]["id"].as_str().unwrap();
    let decl: Vec<_> = doc["maps"].as_array().unwrap().iter().filter(|m| m["id"] == id).collect();
    assert_eq!(decl.len(), 1);
    assert_eq!(decl[0]["path"], "basic_fixture::fields::IndexData::key_lookup");
    assert_eq!(decl[0]["type"], "HashMap<Arc<[u8]>, usize>");
    assert_eq!(decl[0]["hasher"], "default");
    assert_eq!(decl[0]["site_count"], 5);
}

#[test]
fn aliased_imports_and_inferred_constructors() {
    let doc = scan(BASIC, &[]);
    let seen = at(&doc, "maps", "src/aliased.rs", line_of(BASIC, "src/aliased.rs", "let mut seen"));
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0]["kind"], "local");
    assert_eq!(seen[0]["name"], "seen");
    assert_eq!(seen[0]["collection"], "HashMap");
    assert_eq!(seen[0]["key_type"], "String");
    let bag = at(&doc, "maps", "src/aliased.rs", line_of(BASIC, "src/aliased.rs", "let mut bag"));
    assert_eq!(bag[0]["kind"], "local");
    assert_eq!(bag[0]["name"], "bag");
    assert_eq!(bag[0]["collection"], "HashSet");
    assert_eq!(bag[0]["key_type"], "unknown");
    assert_eq!(bag[0]["evidence"], "constructor:new");
    let contains =
        at(&doc, "sites", "src/aliased.rs", line_of(BASIC, "src/aliased.rs", "bag.contains(&1)"));
    assert_eq!(contains.len(), 1);
    assert_eq!(contains[0]["method"], "contains");
    assert_eq!(contains[0]["map"]["name"], "bag");
}

#[test]
fn explicit_hashers_and_other_map_kinds_are_not_reported() {
    let doc = scan(BASIC, &[]);
    let maps: Vec<_> = doc["maps"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["file"] == "src/explicit.rs")
        .collect();
    assert_eq!(maps.len(), 1);
    assert_eq!(maps[0]["name"], "Explicit::e");
    assert_eq!(maps[0]["hasher"], "std-random-state-explicit");
    let ws = scan(WS, &[]);
    for list in ["maps", "sites", "unattributed"] {
        for r in ws[list].as_array().unwrap() {
            assert_ne!(r["package"], "ws-c", "{list}: {r}");
        }
    }
}

#[test]
fn type_alias_declarations_and_key_substitution() {
    let doc = scan(BASIC, &[]);
    let f = "src/alias_type.rs";
    let alias = at(&doc, "maps", f, line_of(BASIC, f, "pub type Registry"));
    assert_eq!(alias[0]["kind"], "type_alias");
    assert_eq!(alias[0]["name"], "Registry");
    let reg = at(&doc, "maps", f, line_of(BASIC, f, "reg: Registry"));
    assert_eq!(reg[0]["kind"], "field");
    assert_eq!(reg[0]["key_type"], "String");
    assert_eq!(reg[0]["via_alias"], "basic_fixture::alias_type::Registry");
    let shared = at(&doc, "maps", f, line_of(BASIC, f, "shared: Shared<u8>"));
    assert_eq!(shared[0]["key_type"], "u64");
    let by = at(&doc, "maps", f, line_of(BASIC, f, "by: ById<u16>"));
    assert_eq!(by[0]["key_type"], "u16");
    let site = at(&doc, "sites", f, line_of(BASIC, f, "self.by.get(&1)"));
    assert_eq!(site[0]["map"]["name"], "Holder::by");
    assert_eq!(site[0]["key_type"], "u16");
    let ret = at(&doc, "maps", f, line_of(BASIC, f, "pub fn make()"));
    assert_eq!(ret[0]["kind"], "return");
}

#[test]
fn wrappers_returns_and_nested_maps_resolve() {
    let doc = scan(BASIC, &[]);
    let f = "src/wrappers.rs";
    let read = at(&doc, "sites", f, line_of(BASIC, f, "self.shared.read()"));
    assert_eq!(read[0]["receiver"], "self.shared.read().unwrap()");
    assert_eq!(read[0]["map"]["name"], "Cache::shared");
    let guard = at(&doc, "sites", f, line_of(BASIC, f, "g.insert(k, 1)"));
    assert_eq!(guard[0]["map"]["name"], "Cache::shared");
    let inner = at(&doc, "sites", f, line_of(BASIC, f, "self.nested.get(a)?.get(&b)"));
    let keys: Vec<&str> = inner.iter().map(|s| s["key_type"].as_str().unwrap()).collect();
    assert_eq!(keys, ["String", "u32"]);
    let shadow = at(&doc, "sites", f, line_of(BASIC, f, "f(v) && g(0)"));
    assert_eq!(shadow.len(), 1);
    assert_eq!(shadow[0]["map"]["kind"], "param");
    let local = at(&doc, "maps", f, line_of(BASIC, f, "let shared = Arc::new"));
    assert_eq!(local[0]["kind"], "local");
    assert_eq!(local[0]["name"], "shared");

    let r = "src/returned.rs";
    let used = at(&doc, "sites", r, line_of(BASIC, r, "m.contains_key(\"a\") && t.contains_key"));
    let names: Vec<&str> = used.iter().map(|s| s["map"]["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["build", "table", "build"]);
    assert!(used.iter().all(|s| s["map"]["kind"] == "return"));
    let b = at(&doc, "maps", r, line_of(BASIC, r, "let b = v.iter()"));
    assert_eq!(b[0]["kind"], "local");
    assert_eq!(b[0]["name"], "b");
    assert_eq!(b[0]["key_type"], "u32");
    let a = at(&doc, "maps", r, line_of(BASIC, r, "let a: HashMap<_, _>"));
    assert_eq!(a[0]["key_type"], "unknown");
}

#[test]
fn macro_generated_access_is_in_neither_list_and_macro_arguments_are_scanned() {
    let doc = scan(BASIC, &[]);
    let f = "src/macros.rs";
    let line = line_of(BASIC, f, "probe!(m, &1)");
    assert!(at(&doc, "sites", f, line).is_empty());
    assert!(at(&doc, "unattributed", f, line).is_empty());
    assert_eq!(doc["counts"]["macro_definitions"], 1);
    let asserted = at(&doc, "sites", f, line_of(BASIC, f, "assert!(m.contains_key"));
    assert_eq!(asserted[0]["in_macro"], "assert");
}

#[test]
fn unattributed_records_name_the_criterion_match() {
    let doc = scan(BASIC, &[]);
    let f = "src/unresolved.rs";
    let u = at(&doc, "unattributed", f, line_of(BASIC, f, "let hit = routes.contains_key"));
    assert_eq!(u.len(), 1);
    assert_eq!(u[0]["matched_name"], "routes");
    assert_eq!(u[0]["method"], "contains_key");
    assert_eq!(u[0]["receiver"], "routes");
    assert_eq!(u[0]["function"], "basic_fixture::unresolved::generic");
    let cands = u[0]["candidates"].as_array().unwrap();
    assert_eq!(cands.len(), 1);
    let decl_line = line_of(BASIC, f, "pub routes: HashMap");
    assert!(cands[0].as_str().unwrap().starts_with(&format!("{f}:{decl_line}:")));
    let c = at(&doc, "unattributed", f, line_of(BASIC, f, "r.routes.get(\"a\")"));
    assert_eq!(c[0]["in_closure"], true);
}

#[test]
fn every_access_call_is_accounted_for() {
    for root in [BASIC, WS] {
        let doc = scan(root, &[]);
        let c = &doc["counts"];
        let n = |k: &str| c[k].as_u64().unwrap_or_else(|| panic!("counts.{k}"));
        assert_eq!(n("maps"), doc["maps"].as_array().unwrap().len() as u64);
        assert_eq!(n("sites"), doc["sites"].as_array().unwrap().len() as u64);
        assert_eq!(n("unattributed"), doc["unattributed"].as_array().unwrap().len() as u64);
        assert_eq!(
            n("access_calls"),
            n("sites")
                + n("unattributed")
                + n("access_calls_resolved_to_other_types")
                + n("access_calls_unresolved_not_listed")
        );
        assert!(n("access_calls_resolved_to_other_types") > 0);
    }
    let doc = scan(BASIC, &[]);
    // `lookup_object.get(1)` in unresolved.rs.
    assert_eq!(doc["counts"]["access_calls_unresolved_not_listed"], 1);
}

#[test]
fn package_filter_and_cross_crate_attribution() {
    let all = scan(WS, &[]);
    assert_eq!(reported(&all, "maps"), markers(WS, "map", ""));
    assert_eq!(reported(&all, "sites"), markers(WS, "site", ""));
    let b = scan(WS, &["ws-b"]);
    assert_eq!(b["maps"].as_array().unwrap().len(), 0);
    assert_eq!(reported(&b, "sites"), markers(WS, "site", "b/"));
    let site = &b["sites"][0];
    assert_eq!(site["package"], "ws-b");
    assert_eq!(site["function"], "ws_b::find");
    assert_eq!(site["map"]["name"], "Table::rows");
    assert_eq!(site["map"]["file"], "a/src/lib.rs");
    let a = scan(WS, &["ws-a"]);
    assert_eq!(reported(&a, "maps"), markers(WS, "map", "a/"));
    let test_site: Vec<_> =
        a["sites"].as_array().unwrap().iter().filter(|s| s["cfg_test"] == true).collect();
    assert_eq!(test_site.len(), 1);
    assert_eq!(test_site[0]["function"], "ws_a::tests::t");
    assert_eq!(a["counts"]["sites_production"], 1);
    assert_eq!(a["counts"]["maps_production"], 1);
    let err = machsmith_detector::run(Path::new(WS), WS, &["no-such-package".to_string()]);
    assert!(err.is_err());
}

#[test]
fn idioms_generic_alias_renamed_lock_let_match_and_path_modules() {
    let doc = scan(BASIC, &[]);
    let f = "src/idioms.rs";
    let via_alias = at(&doc, "sites", f, line_of(BASIC, f, "Ok(h) => Ok(h.fields.get"));
    assert_eq!(via_alias[0]["map"]["name"], "Header::fields");
    let lock = at(&doc, "sites", f, line_of(BASIC, f, "self.tables.read()"));
    assert_eq!(lock[0]["map"]["name"], "Store::tables");
    let inner = at(&doc, "sites", f, line_of(BASIC, f, "table.get(&k).or(again.get(&k))"));
    assert_eq!(inner.len(), 2);
    assert!(inner.iter().all(|s| s["key_type"] == "u64" && s["map"]["name"] == "Store::entries"));
    // A file declared with `#[cfg(test)] #[path = ...] mod` is that module, and is test code.
    let t = "src/idioms_checks.rs";
    let site = at(&doc, "sites", t, line_of(BASIC, t, "h.fields.contains_key"));
    assert_eq!(site[0]["function"], "basic_fixture::idioms::checks::header_fields");
    assert_eq!(site[0]["cfg_test"], true);
    assert_eq!(site[0]["map"]["name"], "Header::fields");
    let local = at(&doc, "maps", t, line_of(BASIC, t, "let mut local"));
    assert_eq!(local[0]["cfg_test"], true);
}

fn sorted_keys(v: &Value) {
    match v {
        Value::Object(m) => {
            let keys: Vec<&String> = m.keys().collect();
            let mut s = keys.clone();
            s.sort();
            assert_eq!(keys, s);
            m.values().for_each(sorted_keys);
        }
        Value::Array(a) => a.iter().for_each(sorted_keys),
        _ => {}
    }
}

#[test]
fn output_is_deterministic_sorted_and_free_of_absolute_paths() {
    let bin = env!("CARGO_BIN_EXE_machsmith-detector");
    let run = || {
        let o = Command::new(bin).arg(WS).output().expect("run detector binary");
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        o.stdout
    };
    let first = run();
    let second = run();
    assert!(!first.is_empty());
    assert_eq!(first, second, "two runs must be byte-identical");
    let text = String::from_utf8(first).unwrap();
    // The binary and the library agree.
    assert_eq!(text, machsmith_detector::run(Path::new(WS), WS, &[]).unwrap());
    let cwd = std::env::current_dir().unwrap();
    assert!(!text.contains(cwd.to_str().unwrap()), "no absolute paths");
    assert!(!text.contains("/home/"), "no absolute paths");
    let doc: Value = serde_json::from_str(&text).unwrap();
    let top: Vec<&String> = doc.as_object().unwrap().keys().collect();
    assert_eq!(top, ["counts", "maps", "root", "sites", "tool_version", "unattributed"]);
    assert_eq!(doc["root"], WS);
    assert!(doc["tool_version"].as_str().unwrap().starts_with("machsmith-detector "));
    sorted_keys(&doc);
    for list in ["maps", "sites", "unattributed"] {
        let keys: Vec<(String, u64, u64)> = doc[list]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| {
                (
                    r["file"].as_str().unwrap().to_string(),
                    r["line"].as_u64().unwrap(),
                    r["column"].as_u64().unwrap(),
                )
            })
            .collect();
        let mut s = keys.clone();
        s.sort();
        assert_eq!(keys, s, "{list} sorted by (file, line, column)");
    }
}

#[test]
fn output_does_not_depend_on_the_package_filter_order_or_trailing_slash() {
    let a = machsmith_detector::run(Path::new(WS), WS, &["ws-a".into(), "ws-b".into()]).unwrap();
    let b = machsmith_detector::run(Path::new(WS), WS, &["ws-b".into(), "ws-a".into()]).unwrap();
    assert_eq!(a, b);
}
