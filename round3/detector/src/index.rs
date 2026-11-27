//! The index of items in the scanned tree, name resolution over `use` declarations, and the
//! conversion from a written type to the resolver's type model.

use crate::discover::{FileEntry, Package};
use crate::ty::{boxed, DeclKey, Ty};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use syn::spanned::Spanned;
use syn::visit::Visit;

pub struct SourceFile {
    pub entry: FileEntry,
    pub ast: Option<syn::File>,
}

#[derive(Default)]
pub struct ModuleInfo {
    pub items: BTreeSet<String>,
    /// Every target a name is imported from, in written order. More than one means the imports
    /// are switched by `cfg`.
    pub uses: BTreeMap<String, Vec<Vec<String>>>,
    pub globs: Vec<Vec<String>>,
    /// Set for the scope of a function body: names not found here are looked up in the module
    /// (or outer body) the function is written in.
    pub lexical_parent: Option<String>,
}

/// Where a type is written: needed to resolve the names in it.
#[derive(Clone)]
pub struct TyCx {
    pub module: String,
    pub file: usize,
    pub generics: Vec<String>,
    /// Generic parameters that have a default type.
    pub defaults: Vec<(String, syn::Type)>,
    pub self_ty: Option<String>,
    /// The type is the body of a type alias.
    pub alias: bool,
}

pub struct EnumInfo {
    pub cx: TyCx,
    /// (variant, fields); tuple fields are named by position.
    pub variants: Vec<(String, Vec<(String, syn::Type)>)>,
}

pub struct StructInfo {
    pub cx: TyCx,
    pub fields: Vec<(String, syn::Type)>,
}

pub struct AliasInfo {
    pub cx: TyCx,
    pub ty: syn::Type,
}

pub struct FnInfo {
    pub cx: TyCx,
    pub ret: Option<syn::Type>,
}

pub struct StaticInfo {
    pub cx: TyCx,
    pub ty: syn::Type,
}

type Subst<'a> = Option<&'a HashMap<String, Ty>>;

#[derive(Clone, Debug, PartialEq)]
pub enum Res {
    /// A path inside the scanned tree (a module, an item, or an item's associated name).
    Local(String),
    /// Anything else, as a `::`-joined path.
    Extern(String),
}

pub enum MapClass {
    Default(MapOcc),
    /// A std hash map or set with a hasher that is not `RandomState`.
    NonDefault,
    NotMap,
}

/// One written occurrence of a default-hasher map type.
#[derive(Clone, Debug)]
pub struct MapOcc {
    pub set: bool,
    /// Key type as written, or `unknown`.
    pub key: String,
    /// `default`, `std-random-state-explicit`, `default-via-type-param` or `cfg-ambiguous`.
    pub hasher: &'static str,
    pub via_alias: Option<String>,
}

#[derive(Default)]
pub struct Index {
    pub packages: Vec<Package>,
    pub files: Vec<SourceFile>,
    pub modules: HashMap<String, ModuleInfo>,
    pub structs: HashMap<String, StructInfo>,
    pub enums: HashMap<String, EnumInfo>,
    pub aliases: HashMap<String, AliasInfo>,
    pub fns: HashMap<String, FnInfo>,
    pub methods: HashMap<String, HashMap<String, FnInfo>>,
    pub derefs: HashMap<String, AliasInfo>,
    pub statics: HashMap<String, StaticInfo>,
    pub cfg_test_modules: HashSet<String>,
    /// Lib crate name -> root module.
    pub crate_roots: HashMap<String, String>,
    /// Results of top-level single-name lookups.
    lookup_cache: RefCell<HashMap<(String, String), Vec<Res>>>,
}

pub const PTR_NAMES: &[&str] = &[
    "Box", "Arc", "Rc", "Cow", "Pin", "Lazy", "LazyLock", "LazyCell", "ManuallyDrop", "MutexGuard",
    "RwLockReadGuard", "RwLockWriteGuard", "MappedMutexGuard", "MappedRwLockReadGuard",
    "MappedRwLockWriteGuard", "OwnedMutexGuard", "OwnedRwLockReadGuard", "OwnedRwLockWriteGuard", "Ref",
    "RefMut",
];
pub const LOCK_NAMES: &[&str] = &["Mutex", "RwLock", "RefCell"];
pub const ONCE_NAMES: &[&str] = &["OnceLock", "OnceCell"];
pub const SEQ_NAMES: &[&str] = &["Vec", "VecDeque"];
pub const OPT_NAMES: &[&str] = &["Option", "Result"];
/// Keyed maps that are not default-hasher std maps. Their own accesses are not reported; their
/// value type is followed. `HashMap` here is any `HashMap` that is not std's (std's is handled
/// before this list is consulted).
pub const OTHER_MAP_NAMES: &[&str] =
    &["BTreeMap", "IndexMap", "FxIndexMap", "FxHashMap", "AHashMap", "HashMap", "DashMap"];

/// Bare names that need no import and are known not to be maps.
pub const BARE_KNOWN: &[&str] = &[
    "u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128", "isize", "f32", "f64",
    "bool", "char", "str", "String",
];

pub fn seg_names(p: &syn::Path) -> Vec<String> {
    p.segments.iter().map(|s| s.ident.to_string()).collect()
}

pub fn type_args(seg: &syn::PathSegment) -> Vec<&syn::Type> {
    match &seg.arguments {
        syn::PathArguments::AngleBracketed(a) => a
            .args
            .iter()
            .filter_map(|g| match g {
                syn::GenericArgument::Type(t) => Some(t),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// Source text of a syntax node with line breaks removed and other blank runs collapsed.
pub fn text<T: Spanned>(node: &T) -> String {
    let raw = node.span().source_text().unwrap_or_default();
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_whitespace() {
            let mut newline = c == '\n';
            while let Some(n) = chars.peek() {
                if n.is_whitespace() {
                    newline |= *n == '\n';
                    chars.next();
                } else {
                    break;
                }
            }
            if !newline {
                out.push(' ');
            }
        } else {
            out.push(c);
        }
    }
    out
}

pub fn key_of(file: usize, path: &syn::Path) -> DeclKey {
    let start = path.segments.first().map(|s| s.ident.span().start()).unwrap_or_else(|| path.span().start());
    DeclKey { file, line: start.line, col: start.column + 1 }
}

pub fn generic_names(g: &syn::Generics) -> Vec<String> {
    g.type_params().map(|t| t.ident.to_string()).collect()
}

pub fn generic_defaults(g: &syn::Generics) -> Vec<(String, syn::Type)> {
    g.type_params().filter_map(|t| t.default.as_ref().map(|d| (t.ident.to_string(), d.clone()))).collect()
}

/// The resolution scope of a function body that declares items or imports of its own.
pub fn body_scope(module: &str, ident: &syn::Ident) -> String {
    let at = ident.span().start();
    format!("{module}::{ident}#{}_{}", at.line, at.column)
}

/// The module a scope belongs to: function-body scopes are stripped.
fn real_module(scope: &str) -> &str {
    let mut m = scope;
    while let Some((p, last)) = m.rsplit_once("::") {
        if last.contains('#') {
            m = p;
        } else {
            break;
        }
    }
    m
}

pub fn is_cfg_test(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|a| {
        let Some(last) = a.path().segments.last() else { return false };
        let name = last.ident.to_string();
        if name == "test" || name == "bench" {
            return true;
        }
        if name != "cfg" {
            return false;
        }
        let syn::Meta::List(list) = &a.meta else { return false };
        let mut has_test = false;
        let mut has_not = false;
        fn idents(ts: proc_macro2::TokenStream, test: &mut bool, not: &mut bool) {
            for t in ts {
                match t {
                    proc_macro2::TokenTree::Ident(i) => {
                        *test |= i == "test";
                        *not |= i == "not";
                    }
                    proc_macro2::TokenTree::Group(g) => idents(g.stream(), test, not),
                    _ => {}
                }
            }
        }
        idents(list.tokens.clone(), &mut has_test, &mut has_not);
        has_test && !has_not
    })
}

fn crate_of(module: &str) -> &str {
    module.split("::").next().unwrap_or(module)
}

fn parent(module: &str) -> String {
    match module.rsplit_once("::") {
        Some((p, _)) => p.to_string(),
        None => module.to_string(),
    }
}

fn std_map_kind(path: &str) -> Option<bool> {
    match path {
        "std::collections::HashMap" | "std::collections::hash_map::HashMap" => Some(false),
        "std::collections::HashSet" | "std::collections::hash_set::HashSet" => Some(true),
        _ => None,
    }
}

fn is_random_state_path(p: &str) -> bool {
    p == "std::collections::hash_map::RandomState" || p == "std::hash::RandomState"
}

fn std_glob_provides(glob: &str, name: &str) -> bool {
    matches!(
        (glob, name),
        ("std::collections", "HashMap")
            | ("std::collections", "HashSet")
            | ("std::collections::hash_map", "HashMap")
            | ("std::collections::hash_set", "HashSet")
    )
}

fn flatten_use(tree: &syn::UseTree, prefix: &mut Vec<String>, m: &mut ModuleInfo) {
    let add = |m: &mut ModuleInfo, bind: String, target: Vec<String>| {
        let targets = m.uses.entry(bind).or_default();
        if !targets.contains(&target) {
            targets.push(target);
        }
    };
    match tree {
        syn::UseTree::Path(p) => {
            prefix.push(p.ident.to_string());
            flatten_use(&p.tree, prefix, m);
            prefix.pop();
        }
        syn::UseTree::Name(n) => {
            let name = n.ident.to_string();
            if name == "self" {
                if let Some(l) = prefix.last().cloned() {
                    add(m, l, prefix.clone());
                }
            } else {
                let mut t = prefix.clone();
                t.push(name.clone());
                add(m, name, t);
            }
        }
        syn::UseTree::Rename(r) => {
            let bind = r.rename.to_string();
            if bind == "_" {
                return;
            }
            let mut target = prefix.clone();
            if r.ident != "self" {
                target.push(r.ident.to_string());
            }
            add(m, bind, target);
        }
        syn::UseTree::Glob(_) => {
            if !prefix.is_empty() && !m.globs.contains(prefix) {
                m.globs.push(prefix.clone());
            }
        }
        syn::UseTree::Group(g) => {
            for t in &g.items {
                flatten_use(t, prefix, m);
            }
        }
    }
}

/// Collects the items written in a function body, at any block depth. It does not enter them.
struct BodyItems {
    items: Vec<syn::Item>,
}

impl<'ast> Visit<'ast> for BodyItems {
    fn visit_item(&mut self, i: &'ast syn::Item) {
        self.items.push(i.clone());
    }
}

struct RawImpl {
    module: String,
    file: usize,
    item: syn::ItemImpl,
}

fn field_list(fields: &syn::Fields) -> Vec<(String, syn::Type)> {
    fields
        .iter()
        .enumerate()
        .map(|(i, f)| (f.ident.as_ref().map(|i| i.to_string()).unwrap_or_else(|| i.to_string()), f.ty.clone()))
        .collect()
}

fn ret_of(sig: &syn::Signature) -> Option<syn::Type> {
    match &sig.output {
        syn::ReturnType::Type(_, t) => Some((**t).clone()),
        syn::ReturnType::Default => None,
    }
}

fn dedup(v: Vec<Res>) -> Vec<Res> {
    let mut out: Vec<Res> = Vec::with_capacity(v.len());
    for r in v {
        if !out.contains(&r) {
            out.push(r);
        }
    }
    out
}

fn join_rest(head: String, rest: &[String]) -> String {
    let mut all = vec![head];
    all.extend(rest.iter().cloned());
    all.join("::")
}

impl Index {
    pub fn build(packages: Vec<Package>, files: Vec<SourceFile>) -> Index {
        let mut ix = Index { packages, ..Default::default() };
        let mut impls = Vec::new();
        for (i, f) in files.iter().enumerate() {
            let module = f.entry.module.join("::");
            // Parents exist even when their own file was not found.
            for n in 1..=f.entry.module.len() {
                ix.modules.entry(f.entry.module[..n].join("::")).or_default();
            }
            if f.entry.target == "src" && !f.entry.module[0].contains('[') {
                ix.crate_roots.entry(f.entry.module[0].clone()).or_insert_with(|| f.entry.module[0].clone());
            }
            if let Some(ast) = &f.ast {
                ix.index_items(&module, i, &ast.items, &mut impls);
            }
        }
        ix.files = files;
        // Inherent impls first, so a trait method never hides an inherent one.
        for pass in [false, true] {
            for raw in &impls {
                if raw.item.trait_.is_some() == pass {
                    ix.index_impl(raw);
                }
            }
        }
        ix
    }

    /// Items and imports written inside a function body get a scope of their own.
    fn index_body(&mut self, module: &str, file: usize, ident: &syn::Ident, block: &syn::Block, impls: &mut Vec<RawImpl>) {
        let mut c = BodyItems { items: Vec::new() };
        c.visit_block(block);
        if c.items.is_empty() {
            return;
        }
        let scope = body_scope(module, ident);
        self.modules.entry(scope.clone()).or_default().lexical_parent = Some(module.to_string());
        self.index_items(&scope, file, &c.items, impls);
    }

    fn index_items(&mut self, module: &str, file: usize, items: &[syn::Item], impls: &mut Vec<RawImpl>) {
        self.modules.entry(module.to_string()).or_default();
        let cx = |g: &syn::Generics, self_ty: Option<String>, alias: bool| TyCx {
            module: module.to_string(),
            file,
            generics: generic_names(g),
            defaults: generic_defaults(g),
            self_ty,
            alias,
        };
        let none = syn::Generics::default();
        for item in items {
            let mut named: Option<String> = None;
            match item {
                syn::Item::Use(u) => {
                    let m = self.modules.get_mut(module).unwrap();
                    flatten_use(&u.tree, &mut Vec::new(), m);
                }
                syn::Item::Mod(m) => {
                    let child = format!("{module}::{}", m.ident);
                    if is_cfg_test(&m.attrs) {
                        self.cfg_test_modules.insert(child.clone());
                    }
                    self.modules.entry(child.clone()).or_default();
                    if let Some((_, content)) = &m.content {
                        self.index_items(&child, file, content, impls);
                    }
                    named = Some(m.ident.to_string());
                }
                syn::Item::Struct(s) => {
                    let path = format!("{module}::{}", s.ident);
                    let info = StructInfo { cx: cx(&s.generics, Some(path.clone()), false), fields: field_list(&s.fields) };
                    self.structs.entry(path).or_insert(info);
                    named = Some(s.ident.to_string());
                }
                syn::Item::Enum(e) => {
                    let path = format!("{module}::{}", e.ident);
                    let variants = e.variants.iter().map(|v| (v.ident.to_string(), field_list(&v.fields))).collect();
                    let info = EnumInfo { cx: cx(&e.generics, Some(path.clone()), false), variants };
                    self.enums.entry(path).or_insert(info);
                    named = Some(e.ident.to_string());
                }
                syn::Item::Union(u) => named = Some(u.ident.to_string()),
                syn::Item::Trait(t) => {
                    for it in &t.items {
                        if let syn::TraitItem::Fn(f) = it {
                            if let Some(b) = &f.default {
                                self.index_body(module, file, &f.sig.ident, b, impls);
                            }
                        }
                    }
                    named = Some(t.ident.to_string());
                }
                syn::Item::Type(t) => {
                    let info = AliasInfo { cx: cx(&t.generics, None, true), ty: (*t.ty).clone() };
                    self.aliases.entry(format!("{module}::{}", t.ident)).or_insert(info);
                    named = Some(t.ident.to_string());
                }
                syn::Item::Fn(f) => {
                    let info = FnInfo { cx: cx(&f.sig.generics, None, false), ret: ret_of(&f.sig) };
                    self.fns.entry(format!("{module}::{}", f.sig.ident)).or_insert(info);
                    self.index_body(module, file, &f.sig.ident, &f.block, impls);
                    named = Some(f.sig.ident.to_string());
                }
                syn::Item::Static(s) => {
                    let info = StaticInfo { cx: cx(&none, None, false), ty: (*s.ty).clone() };
                    self.statics.entry(format!("{module}::{}", s.ident)).or_insert(info);
                    named = Some(s.ident.to_string());
                }
                syn::Item::Const(c) => {
                    let info = StaticInfo { cx: cx(&none, None, false), ty: (*c.ty).clone() };
                    self.statics.entry(format!("{module}::{}", c.ident)).or_insert(info);
                    named = Some(c.ident.to_string());
                }
                syn::Item::Impl(i) => {
                    for it in &i.items {
                        if let syn::ImplItem::Fn(f) = it {
                            self.index_body(module, file, &f.sig.ident, &f.block, impls);
                        }
                    }
                    impls.push(RawImpl { module: module.to_string(), file, item: i.clone() });
                }
                _ => {}
            }
            if let Some(n) = named {
                self.modules.get_mut(module).unwrap().items.insert(n);
            }
        }
    }

    /// Canonical path of an impl's self type, when it is a struct or enum of the scanned tree.
    pub fn impl_self(&self, module: &str, self_ty: &syn::Type) -> Option<String> {
        let mut t = self_ty;
        loop {
            match t {
                syn::Type::Reference(r) => t = &r.elem,
                syn::Type::Paren(p) => t = &p.elem,
                syn::Type::Group(g) => t = &g.elem,
                _ => break,
            }
        }
        let syn::Type::Path(tp) = t else { return None };
        if tp.qself.is_some() {
            return None;
        }
        match self.resolve(module, &seg_names(&tp.path)) {
            Res::Local(p) if self.structs.contains_key(&p) || self.enums.contains_key(&p) => Some(p),
            _ => None,
        }
    }

    fn index_impl(&mut self, raw: &RawImpl) {
        let Some(self_path) = self.impl_self(&raw.module, &raw.item.self_ty) else { return };
        let impl_generics = generic_names(&raw.item.generics);
        let is_deref = raw
            .item
            .trait_
            .as_ref()
            .and_then(|(_, p, _)| p.segments.last())
            .is_some_and(|s| s.ident == "Deref");
        let cx = |generics: Vec<String>| TyCx {
            module: raw.module.clone(),
            file: raw.file,
            generics,
            defaults: Vec::new(),
            self_ty: Some(self_path.clone()),
            alias: false,
        };
        for it in &raw.item.items {
            match it {
                syn::ImplItem::Fn(f) => {
                    let mut generics = impl_generics.clone();
                    generics.extend(generic_names(&f.sig.generics));
                    self.methods
                        .entry(self_path.clone())
                        .or_default()
                        .entry(f.sig.ident.to_string())
                        .or_insert(FnInfo { cx: cx(generics), ret: ret_of(&f.sig) });
                }
                syn::ImplItem::Type(t) if is_deref && t.ident == "Target" => {
                    let info = AliasInfo { cx: cx(impl_generics.clone()), ty: t.ty.clone() };
                    self.derefs.entry(self_path.clone()).or_insert(info);
                }
                _ => {}
            }
        }
    }

    // ---- name resolution -------------------------------------------------------------------

    /// The first resolution of a path (the first written import when imports are `cfg`-switched).
    pub fn resolve(&self, scope: &str, segs: &[String]) -> Res {
        self.resolve_all(scope, segs).into_iter().next().unwrap_or_else(|| Res::Extern(segs.join("::")))
    }

    /// Every resolution of a path: more than one when a name on the way has several imports.
    pub fn resolve_all(&self, scope: &str, segs: &[String]) -> Vec<Res> {
        let mut stack = Vec::new();
        self.resolve_in(scope, segs, &mut stack, 0, None)
    }

    fn resolve_in(
        &self,
        scope: &str,
        segs: &[String],
        stack: &mut Vec<(String, String)>,
        depth: u32,
        skip_use: Option<&str>,
    ) -> Vec<Res> {
        if segs.is_empty() || depth > 24 {
            return vec![Res::Extern(segs.join("::"))];
        }
        let module = real_module(scope);
        let mut i = 1;
        let starts: Vec<Res> = match segs[0].as_str() {
            "crate" => vec![Res::Local(crate_of(module).to_string())],
            "self" => vec![Res::Local(module.to_string())],
            "super" => {
                let mut cur = parent(module);
                while i < segs.len() && segs[i] == "super" {
                    cur = parent(&cur);
                    i += 1;
                }
                vec![Res::Local(cur)]
            }
            name => {
                let found = self.lookup(scope, name, stack, depth, skip_use);
                if !found.is_empty() {
                    found
                } else if let Some(root) = self.crate_roots.get(name) {
                    vec![Res::Local(root.clone())]
                } else {
                    return vec![Res::Extern(segs.join("::"))];
                }
            }
        };
        let rest = &segs[i..];
        let mut out = Vec::new();
        for s in starts {
            match s {
                Res::Local(p) => self.walk(p, rest, stack, depth, &mut out),
                Res::Extern(p) => out.push(Res::Extern(join_rest(p, rest))),
            }
        }
        dedup(out)
    }

    fn walk(&self, cur: String, rest: &[String], stack: &mut Vec<(String, String)>, depth: u32, out: &mut Vec<Res>) {
        if rest.is_empty() {
            out.push(Res::Local(cur));
            return;
        }
        if !self.modules.contains_key(&cur) || depth > 24 {
            out.push(Res::Local(join_rest(cur, rest)));
            return;
        }
        let found = self.lookup(&cur, &rest[0], stack, depth + 1, None);
        if found.is_empty() {
            out.push(Res::Local(join_rest(cur, rest)));
            return;
        }
        for f in found {
            match f {
                Res::Local(p) => self.walk(p, &rest[1..], stack, depth + 1, out),
                Res::Extern(p) => out.push(Res::Extern(join_rest(p, &rest[1..]))),
            }
        }
    }

    /// Looks a single name up in a scope: its items, its `use` names, its glob imports, then
    /// (for a function body) the scope around it. Empty when nothing explains the name.
    fn lookup(
        &self,
        scope: &str,
        name: &str,
        stack: &mut Vec<(String, String)>,
        depth: u32,
        skip_use: Option<&str>,
    ) -> Vec<Res> {
        let top = stack.is_empty() && skip_use.is_none();
        if top {
            if let Some(hit) = self.lookup_cache.borrow().get(&(scope.to_string(), name.to_string())) {
                return hit.clone();
            }
        }
        let found = self.lookup_uncached(scope, name, stack, depth, skip_use);
        if top {
            self.lookup_cache.borrow_mut().insert((scope.to_string(), name.to_string()), found.clone());
        }
        found
    }

    fn lookup_uncached(
        &self,
        scope: &str,
        name: &str,
        stack: &mut Vec<(String, String)>,
        depth: u32,
        skip_use: Option<&str>,
    ) -> Vec<Res> {
        let Some(m) = self.modules.get(scope) else { return Vec::new() };
        if m.items.contains(name) {
            return vec![Res::Local(format!("{scope}::{name}"))];
        }
        let key = (scope.to_string(), name.to_string());
        if depth > 24 || stack.contains(&key) {
            return Vec::new();
        }
        stack.push(key);
        let mut out = Vec::new();
        if skip_use != Some(name) {
            if let Some(targets) = m.uses.get(name) {
                for target in targets {
                    let skip = if target[0] == name { Some(name) } else { None };
                    out.extend(self.resolve_in(scope, target, stack, depth + 1, skip));
                }
            }
        }
        if out.is_empty() {
            let mut from_std = false;
            'globs: for g in &m.globs {
                for r in self.resolve_in(scope, g, stack, depth + 1, None) {
                    match r {
                        Res::Local(p) => {
                            if p == scope {
                                continue;
                            }
                            if self.modules.contains_key(&p) {
                                out = self.lookup(&p, name, stack, depth + 1, None);
                            } else if self.enums.get(&p).is_some_and(|e| e.variants.iter().any(|(v, _)| v == name)) {
                                out = vec![Res::Local(format!("{p}::{name}"))];
                            }
                            if !out.is_empty() {
                                break 'globs;
                            }
                        }
                        Res::Extern(p) => from_std |= std_glob_provides(&p, name),
                    }
                }
            }
            if out.is_empty() && from_std {
                out.push(Res::Extern(format!("std::collections::{name}")));
            }
        }
        if out.is_empty() {
            if let Some(outer) = &m.lexical_parent {
                out = self.lookup(outer, name, stack, depth + 1, None);
            }
        }
        stack.pop();
        dedup(out)
    }

    // ---- map classification ----------------------------------------------------------------

    fn is_random_state(&self, cx: &TyCx, t: &syn::Type) -> bool {
        let syn::Type::Path(tp) = t else { return false };
        if tp.qself.is_some() {
            return false;
        }
        matches!(self.resolve(&cx.module, &seg_names(&tp.path)), Res::Extern(p) if is_random_state_path(&p))
    }

    /// `Some((is a set, ambiguous))` when a path can name std's hash map or set. Ambiguous: the
    /// name also has an import that is something else (`cfg`-switched imports).
    fn std_map_path(&self, scope: &str, segs: &[String]) -> Option<(bool, bool)> {
        let kinds: Vec<Option<bool>> = self
            .resolve_all(scope, segs)
            .iter()
            .map(|r| match r {
                Res::Extern(p) => std_map_kind(p),
                Res::Local(_) => None,
            })
            .collect();
        let set = kinds.iter().flatten().next().copied()?;
        Some((set, kinds.iter().any(|k| k.is_none())))
    }

    /// The `hasher` label for a written hasher argument, or `None` when it is not RandomState.
    fn hasher_arg(&self, cx: &TyCx, arg: &syn::Type, subst: Subst) -> Option<&'static str> {
        if self.is_random_state(cx, arg) {
            return Some("std-random-state-explicit");
        }
        // A generic parameter of the enclosing item in hasher position.
        let syn::Type::Path(tp) = arg else { return None };
        if tp.qself.is_some() || tp.path.segments.len() != 1 {
            return None;
        }
        let g = tp.path.segments[0].ident.to_string();
        if !cx.generics.contains(&g) {
            return None;
        }
        let defaults_to_random_state =
            cx.defaults.iter().any(|(n, d)| *n == g && self.is_random_state(cx, d));
        match subst.and_then(|s| s.get(&g)) {
            // Instantiated with RandomState: certain for an alias (the use is the declaration);
            // for a struct field the declaration exists only when the parameter defaults to it.
            Some(Ty::StdRandomState) if cx.alias || defaults_to_random_state => Some("default-via-type-param"),
            // Not instantiated here (generic code): the parameter's default decides.
            None | Some(Ty::Unknown) if defaults_to_random_state => Some("default-via-type-param"),
            _ => None,
        }
    }

    /// Generic parameters of an alias or struct mapped to the types written at a use, then to
    /// the parameters' defaults.
    fn bind_generics(&self, target: &TyCx, cx: &TyCx, args: &[&syn::Type], depth: u32, rekey: Option<&DeclKey>, subst: Subst) -> HashMap<String, Ty> {
        let mut map = HashMap::new();
        for (i, g) in target.generics.iter().enumerate() {
            let t = match args.get(i) {
                Some(a) => self.ty_of_s(cx, a, depth + 1, rekey, subst),
                None => match target.defaults.iter().find(|(n, _)| n == g) {
                    Some((_, d)) => self.ty_of_s(target, d, depth + 1, None, None),
                    None => Ty::Unknown,
                },
            };
            map.insert(g.clone(), t);
        }
        map
    }

    pub fn map_class(&self, cx: &TyCx, tp: &syn::TypePath, depth: u32) -> MapClass {
        self.map_class_s(cx, tp, depth, None)
    }

    fn map_class_s(&self, cx: &TyCx, tp: &syn::TypePath, depth: u32, subst: Subst) -> MapClass {
        if tp.qself.is_some() || tp.path.segments.is_empty() {
            return MapClass::NotMap;
        }
        let segs = seg_names(&tp.path);
        if segs[0] == "Self" || cx.generics.contains(&segs[0]) {
            return MapClass::NotMap;
        }
        let last = tp.path.segments.last().unwrap();
        let args = type_args(last);
        if let Some((set, ambiguous)) = self.std_map_path(&cx.module, &segs) {
            let n = if set { 1 } else { 2 };
            let mut hasher = if args.len() <= n {
                "default"
            } else if args.len() == n + 1 {
                match self.hasher_arg(cx, args[n], subst) {
                    Some(h) => h,
                    None => return MapClass::NonDefault,
                }
            } else {
                return MapClass::NonDefault;
            };
            if ambiguous {
                hasher = "cfg-ambiguous";
            }
            let key = args.first().map(|a| text(*a)).filter(|k| k != "_" && !k.is_empty());
            return MapClass::Default(MapOcc {
                set,
                key: key.unwrap_or_else(|| "unknown".to_string()),
                hasher,
                via_alias: None,
            });
        }
        let Res::Local(p) = self.resolve(&cx.module, &segs) else { return MapClass::NotMap };
        let Some(alias) = self.aliases.get(&p) else { return MapClass::NotMap };
        if depth > 8 {
            return MapClass::NotMap;
        }
        let bound = self.bind_generics(&alias.cx, cx, &args, depth, None, subst);
        match self.first_map_in_s(&alias.cx, &alias.ty, depth + 1, Some(&bound)) {
            Some(mut occ) => {
                // A key written as one of the alias's own parameters is replaced by the
                // argument written at the use site.
                if let Some(pos) = alias.cx.generics.iter().position(|g| *g == occ.key) {
                    let written = args.get(pos).map(|a| text(*a)).filter(|t| t != "_" && !t.is_empty());
                    occ.key = written.unwrap_or_else(|| "unknown".to_string());
                }
                occ.via_alias = Some(p);
                MapClass::Default(occ)
            }
            None => MapClass::NotMap,
        }
    }

    /// The first default-hasher map written in a type, searching generic arguments in order.
    fn first_map_in_s(&self, cx: &TyCx, t: &syn::Type, depth: u32, subst: Subst) -> Option<MapOcc> {
        if depth > 16 {
            return None;
        }
        match t {
            syn::Type::Path(tp) => {
                if let MapClass::Default(occ) = self.map_class_s(cx, tp, depth, subst) {
                    return Some(occ);
                }
                for seg in &tp.path.segments {
                    for a in type_args(seg) {
                        if let Some(o) = self.first_map_in_s(cx, a, depth + 1, subst) {
                            return Some(o);
                        }
                    }
                }
                None
            }
            syn::Type::Reference(r) => self.first_map_in_s(cx, &r.elem, depth + 1, subst),
            syn::Type::Paren(p) => self.first_map_in_s(cx, &p.elem, depth + 1, subst),
            syn::Type::Group(g) => self.first_map_in_s(cx, &g.elem, depth + 1, subst),
            syn::Type::Slice(s) => self.first_map_in_s(cx, &s.elem, depth + 1, subst),
            syn::Type::Array(a) => self.first_map_in_s(cx, &a.elem, depth + 1, subst),
            syn::Type::Ptr(p) => self.first_map_in_s(cx, &p.elem, depth + 1, subst),
            syn::Type::Tuple(tu) => tu.elems.iter().find_map(|e| self.first_map_in_s(cx, e, depth + 1, subst)),
            _ => None,
        }
    }

    // ---- written type -> model type --------------------------------------------------------

    /// `rekey` is set while expanding a type alias: every map inside the expansion is attributed
    /// to the place where the alias was used.
    pub fn ty_of(&self, cx: &TyCx, t: &syn::Type, depth: u32, rekey: Option<&DeclKey>) -> Ty {
        self.ty_of_s(cx, t, depth, rekey, None)
    }

    /// `subst` maps the generic parameters of the alias or struct being expanded to the types
    /// written at its use site.
    fn ty_of_s(&self, cx: &TyCx, t: &syn::Type, depth: u32, rekey: Option<&DeclKey>, subst: Subst) -> Ty {
        if depth > 16 {
            return Ty::Unknown;
        }
        match t {
            syn::Type::Reference(r) => Ty::Ptr(boxed(self.ty_of_s(cx, &r.elem, depth + 1, rekey, subst))),
            syn::Type::Paren(p) => self.ty_of_s(cx, &p.elem, depth + 1, rekey, subst),
            syn::Type::Group(g) => self.ty_of_s(cx, &g.elem, depth + 1, rekey, subst),
            syn::Type::Slice(s) => Ty::Seq(boxed(self.ty_of_s(cx, &s.elem, depth + 1, rekey, subst))),
            syn::Type::Array(a) => Ty::Seq(boxed(self.ty_of_s(cx, &a.elem, depth + 1, rekey, subst))),
            syn::Type::Tuple(tu) => {
                if tu.elems.is_empty() {
                    Ty::Other
                } else {
                    Ty::Tuple(tu.elems.iter().map(|e| self.ty_of_s(cx, e, depth + 1, rekey, subst)).collect())
                }
            }
            syn::Type::Never(_) => Ty::Other,
            syn::Type::Path(tp) => self.ty_of_path(cx, t, tp, depth, rekey, subst),
            _ => Ty::Unknown,
        }
    }

    fn ty_of_path(
        &self,
        cx: &TyCx,
        whole: &syn::Type,
        tp: &syn::TypePath,
        depth: u32,
        rekey: Option<&DeclKey>,
        subst: Subst,
    ) -> Ty {
        if tp.qself.is_some() || tp.path.segments.is_empty() {
            return Ty::Unknown;
        }
        let segs = seg_names(&tp.path);
        if segs[0] == "Self" {
            return match (&cx.self_ty, segs.len()) {
                (Some(s), 1) => Ty::Named(s.clone(), Vec::new()),
                _ => Ty::Unknown,
            };
        }
        if cx.generics.contains(&segs[0]) {
            return match subst.and_then(|s| s.get(&segs[0])) {
                Some(t) if segs.len() == 1 => t.clone(),
                _ => Ty::Unknown,
            };
        }
        let last = tp.path.segments.last().unwrap();
        let args = type_args(last);
        let inner = |i: usize| match args.get(i) {
            Some(a) => self.ty_of_s(cx, a, depth + 1, rekey, subst),
            None => Ty::Unknown,
        };
        if let Some((set, _)) = self.std_map_path(&cx.module, &segs) {
            return match self.map_class_s(cx, tp, depth, subst) {
                MapClass::Default(_) => Ty::Map {
                    decl: rekey.cloned().unwrap_or_else(|| key_of(cx.file, &tp.path)),
                    set,
                    value: boxed(if set { Ty::Other } else { inner(1) }),
                },
                // A std map with another hasher: not reported, but its values are followed.
                _ if !set => Ty::OtherMap(boxed(inner(1))),
                _ => Ty::Other,
            };
        }
        match self.resolve(&cx.module, &segs) {
            Res::Extern(p) => {
                if is_random_state_path(&p) {
                    return Ty::StdRandomState;
                }
                // The resolved name, so that `use tokio::sync::RwLock as AsyncRwLock` is a lock.
                let name = p.rsplit("::").next().unwrap_or(&p);
                if PTR_NAMES.contains(&name) {
                    Ty::Ptr(boxed(inner(0)))
                } else if OPT_NAMES.contains(&name) {
                    Ty::Opt(boxed(inner(0)))
                } else if LOCK_NAMES.contains(&name) {
                    Ty::Lock(boxed(inner(0)))
                } else if ONCE_NAMES.contains(&name) {
                    Ty::Once(boxed(inner(0)))
                } else if SEQ_NAMES.contains(&name) {
                    Ty::Seq(boxed(inner(0)))
                } else if OTHER_MAP_NAMES.contains(&name) {
                    Ty::OtherMap(boxed(inner(1)))
                } else if self.first_map_in_s(cx, whole, depth + 1, subst).is_some() {
                    // An unknown generic type around a map: it may or may not hand the map out.
                    Ty::Unknown
                } else if segs.len() == 1 && p == segs[0] && !BARE_KNOWN.contains(&name) {
                    // A bare name that no `use`, item or glob explains (a macro-made type, a
                    // generic parameter of an outer item, ...): not known to be anything.
                    Ty::Unknown
                } else {
                    Ty::Other
                }
            }
            Res::Local(p) => {
                if let Some(alias) = self.aliases.get(&p) {
                    let key = rekey.cloned().unwrap_or_else(|| key_of(cx.file, &tp.path));
                    let bound = self.bind_generics(&alias.cx, cx, &args, depth, rekey, subst);
                    return self.ty_of_s(&alias.cx, &alias.ty, depth + 1, Some(&key), Some(&bound));
                }
                if let Some(s) = self.structs.get(&p) {
                    let bound = self.bind_generics(&s.cx, cx, &args, depth, rekey, subst);
                    let list = s.cx.generics.iter().map(|g| bound.get(g).cloned().unwrap_or(Ty::Unknown)).collect();
                    Ty::Named(p, list)
                } else if self.enums.contains_key(&p) {
                    Ty::Named(p, Vec::new())
                } else {
                    Ty::Unknown
                }
            }
        }
    }

    /// The type of a struct field, with the struct's generic parameters bound to `args`.
    pub fn field_ty(&self, strukt: &str, args: &[Ty], field: &str) -> Ty {
        let Some(s) = self.structs.get(strukt) else { return Ty::Unknown };
        let bound: HashMap<String, Ty> = s.cx.generics.iter().cloned().zip(args.iter().cloned()).collect();
        match s.fields.iter().find(|(n, _)| n == field) {
            Some((_, t)) => self.ty_of_s(&s.cx, t, 0, None, Some(&bound)),
            None => Ty::Unknown,
        }
    }

    /// The type of a field of an enum variant, given `Enum::Variant` as a canonical path.
    pub fn variant_field_ty(&self, variant_path: &str, field: &str) -> Option<Ty> {
        let (enum_path, variant) = variant_path.rsplit_once("::")?;
        let e = self.enums.get(enum_path)?;
        let (_, fields) = e.variants.iter().find(|(v, _)| v == variant)?;
        let (_, t) = fields.iter().find(|(n, _)| n == field)?;
        Some(self.ty_of(&e.cx, t, 0, None))
    }

    pub fn ret_ty(&self, f: &FnInfo) -> Ty {
        match &f.ret {
            Some(t) => self.ty_of(&f.cx, t, 0, None),
            None => Ty::Other,
        }
    }
}
