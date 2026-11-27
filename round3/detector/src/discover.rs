//! Finds packages and Rust source files under a root, and gives each file a module path.
//! Nothing here reads the network or runs cargo; a manifest is read only for its names.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

pub struct Package {
    /// `[package] name` as written.
    pub name: String,
    /// Directory relative to the root, `""` for the root itself.
    pub dir: String,
}

pub struct FileEntry {
    /// Path relative to the root, `/` separated.
    pub rel: String,
    pub package: usize,
    /// `src`, `tests`, `benches`, `examples`, `build` or `other`.
    pub target: &'static str,
    /// Module path segments; the first is the crate key.
    pub module: Vec<String>,
}

fn walk(root: &Path, rel: &str, manifests: &mut Vec<String>, sources: &mut Vec<String>) -> Result<(), String> {
    let dir = if rel.is_empty() { root.to_path_buf() } else { root.join(rel) };
    let mut names: Vec<(String, bool)> = Vec::new();
    let rd = fs::read_dir(&dir).map_err(|e| format!("cannot read directory {}: {e}", show(rel)))?;
    for entry in rd {
        let entry = entry.map_err(|e| format!("cannot read directory {}: {e}", show(rel)))?;
        let name = match entry.file_name().into_string() {
            Ok(n) => n,
            Err(_) => continue,
        };
        let ft = entry.file_type().map_err(|e| format!("cannot stat {name}: {e}"))?;
        if ft.is_symlink() {
            continue;
        }
        names.push((name, ft.is_dir()));
    }
    names.sort();
    let has_manifest = names.iter().any(|(n, d)| !d && n == "Cargo.toml");
    for (name, is_dir) in names {
        let child = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
        if is_dir {
            if name.starts_with('.') {
                continue;
            }
            // A cargo build directory: `target` beside a manifest, or anything cargo tagged.
            if (name == "target" && has_manifest) || root.join(&child).join("CACHEDIR.TAG").exists() {
                continue;
            }
            walk(root, &child, manifests, sources)?;
        } else if name == "Cargo.toml" {
            manifests.push(child);
        } else if name.ends_with(".rs") {
            sources.push(child);
        }
    }
    Ok(())
}

fn show(rel: &str) -> &str {
    if rel.is_empty() {
        "."
    } else {
        rel
    }
}

/// Reads `[package] name` and `[lib] name` with a line scan. Returns (package, lib name).
fn manifest_names(text: &str) -> Option<(String, Option<String>)> {
    let mut section = String::new();
    let mut package = None;
    let mut lib = None;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            section = line.trim_matches(|c| c == '[' || c == ']').trim().to_string();
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        if key.trim() != "name" {
            continue;
        }
        let value = value.trim();
        let value = value.split('#').next().unwrap_or("").trim();
        let value = value.trim_matches(|c| c == '"' || c == '\'').to_string();
        if section == "package" && package.is_none() {
            package = Some(value);
        } else if section == "lib" && lib.is_none() {
            lib = Some(value);
        }
    }
    package.map(|p| (p, lib))
}

fn ident(s: &str) -> String {
    s.replace('-', "_")
}

fn modules(parts: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = parts.iter().map(|p| ident(p.strip_suffix(".rs").unwrap_or(p))).collect();
    if out.last().is_some_and(|l| l == "mod") {
        out.pop();
    }
    out
}

/// Crate key and module segments for a file at `comps` (relative to its package directory).
fn module_path(crate_name: &str, comps: &[&str], has_lib: bool) -> (&'static str, Vec<String>) {
    let tagged = |tag: &str, target: &'static str, rest: &[&str]| -> (&'static str, Vec<String>) {
        // rest = [x.rs] | [x, main.rs] | [x, sub.rs, ...]
        let stem = ident(rest[0].strip_suffix(".rs").unwrap_or(rest[0]));
        let mut path = vec![format!("{stem}[{tag}]")];
        if rest.len() > 1 {
            let mut m = modules(&rest[1..]);
            if m.last().is_some_and(|l| l == "main") && m.len() == 1 {
                m.pop();
            }
            path.extend(m);
        }
        (target, path)
    };
    match comps[0] {
        "src" if comps.len() >= 2 => {
            let rest = &comps[1..];
            if rest == ["lib.rs"] {
                ("src", vec![crate_name.to_string()])
            } else if rest == ["main.rs"] {
                let key = if has_lib { format!("{crate_name}[bin]") } else { crate_name.to_string() };
                ("src", vec![key])
            } else if rest[0] == "bin" && rest.len() >= 2 {
                tagged("bin", "src", &rest[1..])
            } else {
                let mut path = vec![crate_name.to_string()];
                path.extend(modules(rest));
                ("src", path)
            }
        }
        "tests" if comps.len() >= 2 => tagged("test", "tests", &comps[1..]),
        "benches" if comps.len() >= 2 => tagged("bench", "benches", &comps[1..]),
        "examples" if comps.len() >= 2 => tagged("example", "examples", &comps[1..]),
        "build.rs" if comps.len() == 1 => ("build", vec!["build[build]".to_string()]),
        _ => {
            let mut path = vec![format!("{crate_name}[other]")];
            path.extend(modules(comps));
            ("other", path)
        }
    }
}

pub fn discover(root: &Path) -> Result<(Vec<Package>, Vec<FileEntry>), String> {
    if !root.is_dir() {
        return Err("root is not a directory".to_string());
    }
    let mut manifests = Vec::new();
    let mut sources = Vec::new();
    walk(root, "", &mut manifests, &mut sources)?;
    // Plain order of the relative path: `a.rs` before `a/b.rs`. File indexes follow it, and
    // every list in the output is ordered by file index.
    manifests.sort();
    sources.sort();

    let mut packages: Vec<Package> = Vec::new();
    let mut crate_names: Vec<String> = Vec::new();
    for m in &manifests {
        let text = fs::read_to_string(root.join(m)).map_err(|e| format!("cannot read {m}: {e}"))?;
        if let Some((name, lib)) = manifest_names(&text) {
            let dir = m.strip_suffix("Cargo.toml").unwrap().trim_end_matches('/').to_string();
            crate_names.push(ident(lib.as_deref().unwrap_or(&name)));
            packages.push(Package { name, dir });
        }
    }
    let source_set: BTreeSet<&str> = sources.iter().map(|s| s.as_str()).collect();
    let mut files = Vec::new();
    let mut implicit: Option<usize> = None;
    for rel in &sources {
        // The package with the longest directory that contains the file.
        let mut best: Option<usize> = None;
        for (i, p) in packages.iter().enumerate() {
            let inside = p.dir.is_empty() || rel.starts_with(&format!("{}/", p.dir));
            if inside && best.is_none_or(|b| packages[b].dir.len() < p.dir.len()) {
                best = Some(i);
            }
        }
        let package = match best {
            Some(i) => i,
            None => match implicit {
                Some(i) => i,
                None => {
                    packages.push(Package { name: "(no package)".to_string(), dir: String::new() });
                    crate_names.push("unpackaged".to_string());
                    implicit = Some(packages.len() - 1);
                    packages.len() - 1
                }
            },
        };
        let dir = &packages[package].dir;
        let inner = if dir.is_empty() { rel.as_str() } else { &rel[dir.len() + 1..] };
        let comps: Vec<&str> = inner.split('/').collect();
        let lib = if dir.is_empty() { "src/lib.rs".to_string() } else { format!("{dir}/src/lib.rs") };
        let has_lib = source_set.contains(lib.as_str());
        let (target, module) = module_path(&crate_names[package], &comps, has_lib);
        files.push(FileEntry { rel: rel.clone(), package, target, module });
    }
    Ok((packages, files))
}
