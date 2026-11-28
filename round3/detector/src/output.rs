//! Builds the JSON document. `serde_json`'s map is ordered by key, so keys come out sorted;
//! every array is sorted here.

use crate::index::Index;
use crate::scan::{Call, Collected, Decl, KIND_CONST, KIND_FIELD, KIND_LOCAL, KIND_PARAM, KIND_STATIC};
use crate::ty::DeclKey;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};

fn id(ix: &Index, k: &DeclKey) -> String {
    format!("{}:{}:{}", ix.files[k.file].entry.rel, k.line, k.col)
}

fn collection(set: bool) -> &'static str {
    if set {
        "HashSet"
    } else {
        "HashMap"
    }
}

fn call_json(ix: &Index, c: &Call) -> Map<String, Value> {
    let f = &ix.files[c.file].entry;
    let mut m = Map::new();
    m.insert("file".into(), json!(f.rel));
    m.insert("line".into(), json!(c.line));
    m.insert("column".into(), json!(c.col));
    m.insert("expr_line".into(), json!(c.expr_line));
    m.insert("method".into(), json!(c.method));
    m.insert("receiver".into(), json!(c.receiver));
    m.insert("function".into(), json!(c.function));
    m.insert("function_name".into(), json!(c.function_name));
    m.insert("self_type".into(), json!(c.self_type));
    m.insert("impl_trait".into(), json!(c.impl_trait));
    m.insert("in_closure".into(), json!(c.in_closure));
    m.insert("in_macro".into(), json!(c.in_macro));
    m.insert("package".into(), json!(ix.packages[f.package].name));
    m.insert("target".into(), json!(f.target));
    m.insert("cfg_test".into(), json!(c.cfg_test));
    m
}

fn bump(m: &mut BTreeMap<String, u64>, k: &str) {
    *m.entry(k.to_string()).or_insert(0) += 1;
}

fn production(target: &str, cfg_test: bool) -> bool {
    target == "src" && !cfg_test
}

pub fn render(ix: &Index, c: &Collected, root_label: &str, packages: &[String]) -> String {
    let selected: Vec<bool> =
        ix.packages.iter().map(|p| packages.is_empty() || packages.contains(&p.name)).collect();
    let file_selected = |file: usize| selected[ix.files[file].entry.package];
    let rel = |file: usize| ix.files[file].entry.rel.as_str();

    // Names of reported declarations, per package, for the `unattributed` rule.
    let mut by_name: HashMap<(usize, &str), Vec<&DeclKey>> = HashMap::new();
    for (k, d) in &c.decls {
        let named = [KIND_FIELD, KIND_LOCAL, KIND_PARAM, KIND_STATIC, KIND_CONST].contains(&d.kind);
        if named && !d.ident.is_empty() && d.ident != "_" {
            by_name.entry((ix.files[k.file].entry.package, d.ident.as_str())).or_default().push(k);
        }
    }

    // sites
    let mut sites: Vec<_> = c.sites.iter().filter(|s| file_selected(s.call.file)).collect();
    sites.sort_by(|a, b| {
        (rel(a.call.file), a.call.line, a.call.col, &a.call.method)
            .cmp(&(rel(b.call.file), b.call.line, b.call.col, &b.call.method))
    });
    let mut site_count: HashMap<&DeclKey, u64> = HashMap::new();
    let mut sites_by_method = BTreeMap::new();
    let mut sites_production = 0u64;
    let mut sites_json = Vec::new();
    for s in &sites {
        let d: &Decl = &c.decls[&s.decl];
        *site_count.entry(&s.decl).or_insert(0) += 1;
        bump(&mut sites_by_method, &s.call.method);
        if production(ix.files[s.call.file].entry.target, s.call.cfg_test) {
            sites_production += 1;
        }
        let mut m = call_json(ix, &s.call);
        m.insert("collection".into(), json!(collection(d.set)));
        m.insert("key_type".into(), json!(d.key_type));
        m.insert("hasher".into(), json!(d.hasher));
        m.insert(
            "map".into(),
            json!({
                "id": id(ix, &s.decl),
                "name": d.name,
                "path": d.path,
                "kind": d.kind,
                "file": rel(s.decl.file),
                "line": s.decl.line,
            }),
        );
        sites_json.push(Value::Object(m));
    }

    // unattributed
    let mut pending: Vec<_> = c.pending.iter().filter(|p| file_selected(p.call.file)).collect();
    pending.sort_by(|a, b| {
        (rel(a.call.file), a.call.line, a.call.col, &a.call.method)
            .cmp(&(rel(b.call.file), b.call.line, b.call.col, &b.call.method))
    });
    let mut unattributed_json = Vec::new();
    let mut unattributed_by_method = BTreeMap::new();
    let mut unattributed_production = 0u64;
    let mut unresolved_json = Vec::new();
    let mut unresolved_by_method = BTreeMap::new();
    let mut unresolved_production = 0u64;
    for p in &pending {
        let package = ix.files[p.call.file].entry.package;
        let candidates = p.name.as_deref().and_then(|n| by_name.get(&(package, n)));
        let Some(candidates) = candidates else {
            // Not resolved and no name match: listed on its own, so that a profile join can
            // still classify the line.
            bump(&mut unresolved_by_method, &p.call.method);
            if production(ix.files[p.call.file].entry.target, p.call.cfg_test) {
                unresolved_production += 1;
            }
            unresolved_json.push(Value::Object(call_json(ix, &p.call)));
            continue;
        };
        bump(&mut unattributed_by_method, &p.call.method);
        if production(ix.files[p.call.file].entry.target, p.call.cfg_test) {
            unattributed_production += 1;
        }
        let ids: BTreeSet<String> = candidates.iter().map(|k| id(ix, k)).collect();
        let mut m = call_json(ix, &p.call);
        m.insert("matched_name".into(), json!(p.name));
        m.insert("candidates".into(), json!(ids));
        unattributed_json.push(Value::Object(m));
    }

    // maps (BTreeMap order is (file index, line, col); file indexes are in path order)
    let mut maps_json = Vec::new();
    let mut by_kind = BTreeMap::new();
    let mut by_collection = BTreeMap::new();
    let mut by_hasher = BTreeMap::new();
    let mut maps_production = 0u64;
    let mut maps_with_sites = 0u64;
    for (k, d) in &c.decls {
        if !file_selected(k.file) {
            continue;
        }
        let f = &ix.files[k.file].entry;
        bump(&mut by_kind, d.kind);
        bump(&mut by_collection, collection(d.set));
        bump(&mut by_hasher, d.hasher);
        if production(f.target, d.cfg_test) {
            maps_production += 1;
        }
        let n = site_count.get(k).copied().unwrap_or(0);
        if n > 0 {
            maps_with_sites += 1;
        }
        maps_json.push(json!({
            "id": id(ix, k),
            "file": f.rel,
            "line": k.line,
            "column": k.col,
            "kind": d.kind,
            "name": d.name,
            "path": d.path,
            "collection": collection(d.set),
            "key_type": d.key_type,
            "hasher": d.hasher,
            "type": d.type_text,
            "via_alias": d.via_alias,
            "evidence": d.evidence,
            "package": ix.packages[f.package].name,
            "target": f.target,
            "cfg_test": d.cfg_test,
            "site_count": n,
        }));
    }

    // Every access call, by enclosing function. The hot join needs to know that a function has
    // no access call other than the one it is about to credit.
    #[derive(Default)]
    struct PerFn {
        sites: u64,
        unattributed: u64,
        unresolved: u64,
        other: u64,
    }
    let mut per_fn: BTreeMap<(String, Option<String>, Option<String>, String), PerFn> = BTreeMap::new();
    let mut tally = |c: &Call, pick: fn(&mut PerFn) -> &mut u64| {
        let package = ix.packages[ix.files[c.file].entry.package].name.clone();
        let key = (c.function.clone(), c.self_type.clone(), c.function_name.clone(), package);
        *pick(per_fn.entry(key).or_default()) += 1;
    };
    for s in &sites {
        tally(&s.call, |f| &mut f.sites);
    }
    for p in &pending {
        let package = ix.files[p.call.file].entry.package;
        if p.name.as_deref().is_some_and(|n| by_name.contains_key(&(package, n))) {
            tally(&p.call, |f| &mut f.unattributed);
        } else {
            tally(&p.call, |f| &mut f.unresolved);
        }
    }
    for c in c.other.iter().filter(|c| file_selected(c.file)) {
        tally(c, |f| &mut f.other);
    }
    let functions_json: Vec<Value> = per_fn
        .iter()
        .map(|((function, self_type, function_name, package), n)| {
            json!({
                "function": function,
                "self_type": self_type,
                "function_name": function_name,
                "package": package,
                "access_calls": n.sites + n.unattributed + n.unresolved + n.other,
                "sites": n.sites,
                "unattributed": n.unattributed,
                "unresolved": n.unresolved,
                "resolved_to_other_types": n.other,
            })
        })
        .collect();

    // per-file tallies
    let mut files_scanned = 0u64;
    let mut unparsed = Vec::new();
    let (mut access, mut other, mut mp, mut mu, mut md, mut ctor) = (0u64, 0u64, 0u64, 0u64, 0u64, 0u64);
    for (i, f) in ix.files.iter().enumerate() {
        if !file_selected(i) {
            continue;
        }
        files_scanned += 1;
        if f.ast.is_none() {
            unparsed.push(f.entry.rel.clone());
        }
        let fc = &c.counts[i];
        access += fc.access_calls;
        other += fc.resolved_other;
        mp += fc.macro_parsed;
        mu += fc.macro_unparsed;
        md += fc.macro_definitions;
        ctor += fc.constructor_calls;
    }
    let mut package_names: Vec<&str> =
        ix.packages.iter().zip(&selected).filter(|(_, s)| **s).map(|(p, _)| p.name.as_str()).collect();
    package_names.sort();

    let counts = json!({
        "packages": package_names,
        "files_scanned": files_scanned,
        "files_unparsed": unparsed,
        "maps": maps_json.len(),
        "maps_by_kind": by_kind,
        "maps_by_collection": by_collection,
        "maps_by_hasher": by_hasher,
        "maps_production": maps_production,
        "maps_with_sites": maps_with_sites,
        "sites": sites_json.len(),
        "sites_by_method": sites_by_method,
        "sites_production": sites_production,
        "unattributed": unattributed_json.len(),
        "unattributed_by_method": unattributed_by_method,
        "unattributed_production": unattributed_production,
        "access_calls": access,
        "access_calls_resolved_to_other_types": other,
        "access_calls_unresolved_not_listed": unresolved_json.len(),
        "unresolved": unresolved_json.len(),
        "unresolved_by_method": unresolved_by_method,
        "unresolved_production": unresolved_production,
        "constructor_calls": ctor,
        "macro_calls_scanned": mp,
        "macro_calls_not_scanned": mu,
        "macro_definitions": md,
    });
    let doc = json!({
        "tool_version": crate::TOOL_VERSION,
        "root": root_label,
        "maps": maps_json,
        "sites": sites_json,
        "unattributed": unattributed_json,
        "unresolved": unresolved_json,
        "functions": functions_json,
        "counts": counts,
    });
    let mut text = serde_json::to_string_pretty(&doc).expect("serializable");
    text.push('\n');
    text
}
