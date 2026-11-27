//! Static half of the `default-siphash-on-hot-map` detector.
//!
//! Given a Rust source tree it lists every `std::collections::HashMap` / `HashSet` that uses the
//! default hasher, and every `get` / `contains_key` / `contains` / `insert` / `entry` call on
//! one. It parses with `syn`; it does not run the compiler. See `README.md` for the method, the
//! exact `unattributed` rule and the blind spots.

mod discover;
mod index;
mod output;
mod scan;
mod ty;

use std::path::Path;

pub const TOOL_VERSION: &str = concat!("machsmith-detector ", env!("CARGO_PKG_VERSION"));

/// Scans `root` and returns the JSON document. `root_label` is echoed as `root`. `packages`
/// limits what is reported (the whole tree is still read, so names resolve across crates).
pub fn run(root: &Path, root_label: &str, packages: &[String]) -> Result<String, String> {
    let (pkgs, entries) = discover::discover(root)?;
    for p in packages {
        if !pkgs.iter().any(|k| &k.name == p) {
            let mut known: Vec<&str> = pkgs.iter().map(|k| k.name.as_str()).collect();
            known.sort();
            return Err(format!("no package named {p:?} under the root; found: {}", known.join(", ")));
        }
    }
    let mut files = Vec::with_capacity(entries.len());
    for entry in entries {
        let ast = std::fs::read_to_string(root.join(&entry.rel)).ok().and_then(|src| syn::parse_file(&src).ok());
        files.push(index::SourceFile { entry, ast });
    }
    apply_path_attributes(&mut files);
    let ix = index::Index::build(pkgs, files);
    let collected = scan::scan(&ix);
    Ok(output::render(&ix, &collected, root_label, packages))
}

/// `#[path = "x.rs"] mod name;` at the top level of a file: the named file is the module
/// `<declaring module>::name`, whatever its location says.
fn apply_path_attributes(files: &mut [index::SourceFile]) {
    let by_rel: std::collections::HashMap<String, usize> =
        files.iter().enumerate().map(|(i, f)| (f.entry.rel.clone(), i)).collect();
    let mut done = std::collections::HashSet::new();
    for _ in 0..8 {
        let mut changes = Vec::new();
        for f in files.iter() {
            let Some(ast) = &f.ast else { continue };
            let dir = f.entry.rel.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
            for item in &ast.items {
                let syn::Item::Mod(m) = item else { continue };
                if m.content.is_some() {
                    continue;
                }
                for a in &m.attrs {
                    if !a.path().is_ident("path") {
                        continue;
                    }
                    let syn::Meta::NameValue(nv) = &a.meta else { continue };
                    let syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Str(lit), .. }) = &nv.value else { continue };
                    let mut parts: Vec<&str> = dir.split('/').filter(|p| !p.is_empty()).collect();
                    let value = lit.value();
                    let mut escaped = false;
                    for p in value.split('/') {
                        match p {
                            "" | "." => {}
                            ".." => escaped |= parts.pop().is_none(),
                            other => parts.push(other),
                        }
                    }
                    if escaped {
                        continue;
                    }
                    if let Some(&target) = by_rel.get(&parts.join("/")) {
                        let mut module = f.entry.module.clone();
                        module.push(m.ident.to_string());
                        changes.push((target, module, f.entry.target));
                    }
                }
            }
        }
        // The first declaration (in file order) of a file wins.
        let mut changed = false;
        done.clear();
        for (target, module, kind) in changes {
            if done.insert(target) && files[target].entry.module != module {
                files[target].entry.module = module;
                files[target].entry.target = kind;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
}
