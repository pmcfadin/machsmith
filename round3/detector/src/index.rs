//! The index of items in the scanned tree, name resolution over `use` declarations, and the
//! conversion from a written type to the resolver's type model.

use crate::discover::{FileEntry, Package};
use crate::ty::{boxed, DeclKey, Ty};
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
    pub uses: BTreeMap<String, Vec<String>>,
    pub globs: Vec<Vec<String>>,
}

/// Where a type is written: needed to resolve the names in it.
#[derive(Clone, Debug)]
pub struct TyCx {
    pub module: String,
    pub file: usize,
    pub generics: Vec<String>,
    pub self_ty: Option<String>,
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
    /// `default` or `std-random-state-explicit`.
    pub hasher: &'static str,
    pub via_alias: Option<String>,
}

#[derive(Default)]
pub struct Index {
    pub packages: Vec<Package>,
    pub files: Vec<SourceFile>,
    pub modules: HashMap<String, ModuleInfo>,
    pub structs: HashMap<String, StructInfo>,
    pub enums: HashSet<String>,
    pub aliases: HashMap<String, AliasInfo>,
    pub fns: HashMap<String, FnInfo>,
    pub methods: HashMap<String, HashMap<String, FnInfo>>,
    pub derefs: HashMap<String, AliasInfo>,
    pub statics: HashMap<String, StaticInfo>,
    pub cfg_test_modules: HashSet<String>,
    /// Lib crate name -> root module.
    pub crate_roots: HashMap<String, String>,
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
    match tree {
        syn::UseTree::Path(p) => {
            prefix.push(p.ident.to_string());
            flatten_use(&p.tree, prefix, m);
            prefix.pop();
        }
        syn::UseTree::Name(n) => {
            let name = n.ident.to_string();
            let (bind, target) = if name == "self" {
                match prefix.last() {
                    Some(l) => (l.clone(), prefix.clone()),
                    None => return,
                }
            } else {
                let mut t = prefix.clone();
                t.push(name.clone());
                (name, t)
            };
            m.uses.entry(bind).or_insert(target);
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
            m.uses.entry(bind).or_insert(target);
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

/// Collects `use` declarations written inside function bodies.
struct BodyUses<'a> {
    module: &'a mut ModuleInfo,
}

impl<'ast> Visit<'ast> for BodyUses<'_> {
    fn visit_item_use(&mut self, u: &'ast syn::ItemUse) {
        flatten_use(&u.tree, &mut Vec::new(), self.module);
    }
    fn visit_item_mod(&mut self, _: &'ast syn::ItemMod) {}
}

struct RawImpl {
    module: String,
    file: usize,
    item: syn::ItemImpl,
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

    fn index_items(&mut self, module: &str, file: usize, items: &[syn::Item], impls: &mut Vec<RawImpl>) {
        self.modules.entry(module.to_string()).or_default();
        let cx = |generics: Vec<String>| TyCx { module: module.to_string(), file, generics, self_ty: None };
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
                    let mut fields = Vec::new();
                    for (i, f) in s.fields.iter().enumerate() {
                        let name = f.ident.as_ref().map(|i| i.to_string()).unwrap_or_else(|| i.to_string());
                        fields.push((name, f.ty.clone()));
                    }
                    let path = format!("{module}::{}", s.ident);
                    let mut c = cx(generic_names(&s.generics));
                    c.self_ty = Some(path.clone());
                    self.structs.entry(path).or_insert(StructInfo { cx: c, fields });
                    named = Some(s.ident.to_string());
                }
                syn::Item::Enum(e) => {
                    self.enums.insert(format!("{module}::{}", e.ident));
                    named = Some(e.ident.to_string());
                }
                syn::Item::Union(u) => named = Some(u.ident.to_string()),
                syn::Item::Trait(t) => named = Some(t.ident.to_string()),
                syn::Item::Type(t) => {
                    let info = AliasInfo { cx: cx(generic_names(&t.generics)), ty: (*t.ty).clone() };
                    self.aliases.entry(format!("{module}::{}", t.ident)).or_insert(info);
                    named = Some(t.ident.to_string());
                }
                syn::Item::Fn(f) => {
                    let ret = match &f.sig.output {
                        syn::ReturnType::Type(_, t) => Some((**t).clone()),
                        syn::ReturnType::Default => None,
                    };
                    let info = FnInfo { cx: cx(generic_names(&f.sig.generics)), ret };
                    self.fns.entry(format!("{module}::{}", f.sig.ident)).or_insert(info);
                    let m = self.modules.get_mut(module).unwrap();
                    BodyUses { module: m }.visit_block(&f.block);
                    named = Some(f.sig.ident.to_string());
                }
                syn::Item::Static(s) => {
                    let info = StaticInfo { cx: cx(Vec::new()), ty: (*s.ty).clone() };
                    self.statics.entry(format!("{module}::{}", s.ident)).or_insert(info);
                    named = Some(s.ident.to_string());
                }
                syn::Item::Const(c) => {
                    let info = StaticInfo { cx: cx(Vec::new()), ty: (*c.ty).clone() };
                    self.statics.entry(format!("{module}::{}", c.ident)).or_insert(info);
                    named = Some(c.ident.to_string());
                }
                syn::Item::Impl(i) => {
                    let m = self.modules.get_mut(module).unwrap();
                    BodyUses { module: m }.visit_item_impl(i);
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
            Res::Local(p) if self.structs.contains_key(&p) || self.enums.contains(&p) => Some(p),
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
        for it in &raw.item.items {
            match it {
                syn::ImplItem::Fn(f) => {
                    let mut generics = impl_generics.clone();
                    generics.extend(generic_names(&f.sig.generics));
                    let ret = match &f.sig.output {
                        syn::ReturnType::Type(_, t) => Some((**t).clone()),
                        syn::ReturnType::Default => None,
                    };
                    let cx = TyCx {
                        module: raw.module.clone(),
                        file: raw.file,
                        generics,
                        self_ty: Some(self_path.clone()),
                    };
                    self.methods
                        .entry(self_path.clone())
                        .or_default()
                        .entry(f.sig.ident.to_string())
                        .or_insert(FnInfo { cx, ret });
                }
                syn::ImplItem::Type(t) if is_deref && t.ident == "Target" => {
                    let cx = TyCx {
                        module: raw.module.clone(),
                        file: raw.file,
                        generics: impl_generics.clone(),
                        self_ty: Some(self_path.clone()),
                    };
                    self.derefs.entry(self_path.clone()).or_insert(AliasInfo { cx, ty: t.ty.clone() });
                }
                _ => {}
            }
        }
    }

    // ---- name resolution -------------------------------------------------------------------

    pub fn resolve(&self, module: &str, segs: &[String]) -> Res {
        let mut visited = HashSet::new();
        self.resolve_in(module, segs, &mut visited, 0, None)
    }

    fn resolve_in(
        &self,
        module: &str,
        segs: &[String],
        visited: &mut HashSet<(String, String)>,
        depth: u32,
        skip_use: Option<&str>,
    ) -> Res {
        if segs.is_empty() || depth > 24 {
            return Res::Extern(segs.join("::"));
        }
        let mut cur: String;
        let mut i = 1;
        match segs[0].as_str() {
            "crate" => cur = crate_of(module).to_string(),
            "self" => cur = module.to_string(),
            "super" => {
                cur = parent(module);
                while i < segs.len() && segs[i] == "super" {
                    cur = parent(&cur);
                    i += 1;
                }
            }
            name => match self.lookup(module, name, visited, depth, skip_use) {
                Some(Res::Local(p)) => cur = p,
                Some(Res::Extern(p)) => {
                    let mut all = vec![p];
                    all.extend(segs[1..].iter().cloned());
                    return Res::Extern(all.join("::"));
                }
                None => match self.crate_roots.get(name) {
                    Some(root) => cur = root.clone(),
                    None => return Res::Extern(segs.join("::")),
                },
            },
        }
        while i < segs.len() {
            if !self.modules.contains_key(&cur) {
                return Res::Local(format!("{cur}::{}", segs[i..].join("::")));
            }
            match self.lookup(&cur, &segs[i], visited, depth + 1, None) {
                Some(Res::Local(p)) => cur = p,
                Some(Res::Extern(p)) => {
                    let mut all = vec![p];
                    all.extend(segs[i + 1..].iter().cloned());
                    return Res::Extern(all.join("::"));
                }
                None => return Res::Local(format!("{cur}::{}", segs[i..].join("::"))),
            }
            i += 1;
        }
        Res::Local(cur)
    }

    /// Looks a single name up in a module: its items, its `use` names, then its glob imports.
    fn lookup(
        &self,
        module: &str,
        name: &str,
        visited: &mut HashSet<(String, String)>,
        depth: u32,
        skip_use: Option<&str>,
    ) -> Option<Res> {
        let m = self.modules.get(module)?;
        if m.items.contains(name) {
            return Some(Res::Local(format!("{module}::{name}")));
        }
        if skip_use != Some(name) {
            if let Some(target) = m.uses.get(name) {
                let skip = if target[0] == name { Some(name) } else { None };
                return Some(self.resolve_in(module, target, visited, depth + 1, skip));
            }
        }
        if depth > 24 || !visited.insert((module.to_string(), name.to_string())) {
            return None;
        }
        let mut from_std = false;
        for g in &m.globs {
            match self.resolve_in(module, g, visited, depth + 1, None) {
                Res::Local(p) => {
                    if p != module && self.modules.contains_key(&p) {
                        if let Some(r) = self.lookup(&p, name, visited, depth + 1, None) {
                            return Some(r);
                        }
                    }
                }
                Res::Extern(p) => from_std |= std_glob_provides(&p, name),
            }
        }
        if from_std {
            return Some(Res::Extern(format!("std::collections::{name}")));
        }
        None
    }

    // ---- map classification ----------------------------------------------------------------

    fn is_random_state(&self, cx: &TyCx, t: &syn::Type) -> bool {
        let syn::Type::Path(tp) = t else { return false };
        if tp.qself.is_some() {
            return false;
        }
        matches!(
            self.resolve(&cx.module, &seg_names(&tp.path)),
            Res::Extern(p) if p == "std::collections::hash_map::RandomState" || p == "std::hash::RandomState"
        )
    }

    pub fn map_class(&self, cx: &TyCx, tp: &syn::TypePath, depth: u32) -> MapClass {
        if tp.qself.is_some() || tp.path.segments.is_empty() {
            return MapClass::NotMap;
        }
        let segs = seg_names(&tp.path);
        if segs[0] == "Self" || cx.generics.contains(&segs[0]) {
            return MapClass::NotMap;
        }
        let last = tp.path.segments.last().unwrap();
        let args = type_args(last);
        match self.resolve(&cx.module, &segs) {
            Res::Extern(p) => {
                let Some(set) = std_map_kind(&p) else { return MapClass::NotMap };
                let n = if set { 1 } else { 2 };
                let hasher = if args.len() <= n {
                    "default"
                } else if args.len() == n + 1 && self.is_random_state(cx, args[n]) {
                    "std-random-state-explicit"
                } else {
                    return MapClass::NonDefault;
                };
                let key = args.first().map(|a| text(*a)).filter(|k| k != "_" && !k.is_empty());
                MapClass::Default(MapOcc {
                    set,
                    key: key.unwrap_or_else(|| "unknown".to_string()),
                    hasher,
                    via_alias: None,
                })
            }
            Res::Local(p) => {
                let Some(alias) = self.aliases.get(&p) else { return MapClass::NotMap };
                if depth > 8 {
                    return MapClass::NotMap;
                }
                match self.first_map_in(&alias.cx, &alias.ty, depth + 1) {
                    Some(mut occ) => {
                        // A key written as one of the alias's own parameters is replaced by the
                        // argument written at the use site.
                        if let Some(pos) = alias.cx.generics.iter().position(|g| *g == occ.key) {
                            occ.key = match args.get(pos) {
                                Some(a) => {
                                    let t = text(*a);
                                    if t == "_" || t.is_empty() {
                                        "unknown".to_string()
                                    } else {
                                        t
                                    }
                                }
                                None => "unknown".to_string(),
                            };
                        }
                        occ.via_alias = Some(p);
                        MapClass::Default(occ)
                    }
                    None => MapClass::NotMap,
                }
            }
        }
    }

    /// The first default-hasher map written in a type, searching generic arguments in order.
    pub fn first_map_in(&self, cx: &TyCx, t: &syn::Type, depth: u32) -> Option<MapOcc> {
        if depth > 16 {
            return None;
        }
        match t {
            syn::Type::Path(tp) => {
                if let MapClass::Default(occ) = self.map_class(cx, tp, depth) {
                    return Some(occ);
                }
                for seg in &tp.path.segments {
                    for a in type_args(seg) {
                        if let Some(o) = self.first_map_in(cx, a, depth + 1) {
                            return Some(o);
                        }
                    }
                }
                None
            }
            syn::Type::Reference(r) => self.first_map_in(cx, &r.elem, depth + 1),
            syn::Type::Paren(p) => self.first_map_in(cx, &p.elem, depth + 1),
            syn::Type::Group(g) => self.first_map_in(cx, &g.elem, depth + 1),
            syn::Type::Slice(s) => self.first_map_in(cx, &s.elem, depth + 1),
            syn::Type::Array(a) => self.first_map_in(cx, &a.elem, depth + 1),
            syn::Type::Ptr(p) => self.first_map_in(cx, &p.elem, depth + 1),
            syn::Type::Tuple(tu) => tu.elems.iter().find_map(|e| self.first_map_in(cx, e, depth + 1)),
            _ => None,
        }
    }

    // ---- written type -> model type --------------------------------------------------------

    /// `rekey` is set while expanding a type alias: every map inside the expansion is attributed
    /// to the place where the alias was used.
    pub fn ty_of(&self, cx: &TyCx, t: &syn::Type, depth: u32, rekey: Option<&DeclKey>) -> Ty {
        self.ty_of_s(cx, t, depth, rekey, None)
    }

    /// `subst` maps the generic parameters of the alias being expanded to the types written at
    /// its use site.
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
            syn::Type::Tuple(_) => {
                if self.first_map_in(cx, t, depth + 1).is_some() {
                    Ty::Unknown
                } else {
                    Ty::Other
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
                (Some(s), 1) => Ty::Named(s.clone()),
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
        match self.resolve(&cx.module, &segs) {
            Res::Extern(p) => {
                if let Some(set) = std_map_kind(&p) {
                    return match self.map_class(cx, tp, depth) {
                        MapClass::Default(_) => Ty::Map {
                            decl: rekey.cloned().unwrap_or_else(|| key_of(cx.file, &tp.path)),
                            set,
                            value: boxed(if set { Ty::Other } else { inner(1) }),
                        },
                        _ => Ty::Other,
                    };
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
                } else if self.first_map_in(cx, whole, depth + 1).is_some() {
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
                    let mut map = HashMap::new();
                    for (i, g) in alias.cx.generics.iter().enumerate() {
                        if let Some(a) = args.get(i) {
                            map.insert(g.clone(), self.ty_of_s(cx, a, depth + 1, rekey, subst));
                        }
                    }
                    return self.ty_of_s(&alias.cx, &alias.ty, depth + 1, Some(&key), Some(&map));
                }
                if self.structs.contains_key(&p) || self.enums.contains(&p) {
                    Ty::Named(p)
                } else {
                    Ty::Unknown
                }
            }
        }
    }

    pub fn field_ty(&self, strukt: &str, field: &str) -> Ty {
        let Some(s) = self.structs.get(strukt) else { return Ty::Unknown };
        match s.fields.iter().find(|(n, _)| n == field) {
            Some((_, t)) => self.ty_of(&s.cx, t, 0, None),
            None => Ty::Unknown,
        }
    }

    pub fn ret_ty(&self, f: &FnInfo) -> Ty {
        match &f.ret {
            Some(t) => self.ty_of(&f.cx, t, 0, None),
            None => Ty::Other,
        }
    }
}
