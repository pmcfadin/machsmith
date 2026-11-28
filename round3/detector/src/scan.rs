//! Walks every file once: records map declarations (every written default-hasher map type and
//! every let-bound constructor call) and every call to an access method, with the receiver
//! resolved through local scopes, struct fields, wrappers and function return types.

use crate::index::{
    body_scope, generic_defaults, generic_names, is_cfg_test, key_of, seg_names, text, type_args, Index, MapClass,
    MapOcc, Res, TyCx, LOCK_NAMES, ONCE_NAMES, PTR_NAMES,
};
use crate::ty::{boxed, DeclKey, Ty};
use std::collections::{BTreeMap, HashMap};
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};

pub const ACCESS: &[&str] = &["get", "contains_key", "contains", "insert", "entry"];
const MAP_ACCESS: &[&str] = &["get", "contains_key", "insert", "entry"];
const SET_ACCESS: &[&str] = &["get", "contains", "insert"];

/// Calls that the receiver-name rule of `unattributed` looks through.
pub const TRANSPARENT_CALLS: &[&str] = &[
    "lock", "read", "write", "try_lock", "try_read", "try_write", "blocking_lock", "blocking_read",
    "blocking_write", "borrow", "borrow_mut", "unwrap", "expect", "as_ref", "as_mut", "clone", "deref",
    "deref_mut", "get_mut",
];

const IDENTITY: &[&str] = &[
    "clone", "as_ref", "as_mut", "as_deref", "as_deref_mut", "to_owned", "deref", "deref_mut", "by_ref", "cloned",
    "copied", "borrow", "borrow_mut",
];
const UNWRAP: &[&str] = &["unwrap", "expect", "unwrap_or_default", "unwrap_or", "unwrap_or_else", "unwrap_unchecked"];
const OPT_KEEP: &[&str] =
    &["ok_or", "ok_or_else", "map_err", "or", "or_else", "take", "ok", "filter", "context", "with_context", "inspect"];
const OPT_INNER: &[&str] = &["get_or_insert_with", "get_or_insert", "get_or_insert_default", "insert"];
const LOCK_CALLS: &[&str] = &[
    "lock", "read", "write", "try_lock", "try_read", "try_write", "blocking_lock", "blocking_read",
    "blocking_write", "borrow", "borrow_mut", "try_borrow", "try_borrow_mut", "get_mut", "into_inner",
    "upgradable_read", "lock_owned", "read_owned", "write_owned", "lock_arc", "read_arc", "write_arc",
];
const SEQ_OPT: &[&str] =
    &["get", "get_mut", "first", "last", "first_mut", "last_mut", "pop", "pop_front", "pop_back", "front", "back"];
const TO_ITER: &[&str] = &["iter", "iter_mut", "into_iter", "drain"];
const ITER_OPT: &[&str] = &["next", "next_back", "last", "nth", "find", "peek"];
const ITER_KEEP: &[&str] =
    &["rev", "skip", "take", "filter", "peekable", "chain", "step_by", "skip_while", "take_while", "inspect"];
const ENTRY_VALUE: &[&str] = &["or_insert", "or_insert_with", "or_insert_with_key", "or_default"];

const EXTERN_CTORS: &[&str] =
    &["new", "default", "with_capacity", "with_hasher", "with_capacity_and_hasher", "from_iter"];

pub const KIND_FIELD: &str = "field";
pub const KIND_LOCAL: &str = "local";
pub const KIND_PARAM: &str = "param";
pub const KIND_RETURN: &str = "return";
pub const KIND_STATIC: &str = "static";
pub const KIND_CONST: &str = "const";
pub const KIND_ALIAS: &str = "type_alias";
pub const KIND_OTHER: &str = "other";
pub const KIND_EXPR: &str = "expression";

pub struct Decl {
    pub kind: &'static str,
    /// The bare field, variable, static or alias name; empty for `return`, `other`, `expression`.
    pub ident: String,
    pub name: String,
    pub path: String,
    pub set: bool,
    pub key_type: String,
    pub hasher: &'static str,
    pub type_text: String,
    pub via_alias: Option<String>,
    pub evidence: String,
    pub cfg_test: bool,
}

#[derive(Clone)]
pub struct Call {
    pub file: usize,
    pub line: usize,
    pub col: usize,
    pub expr_line: usize,
    pub method: String,
    pub receiver: String,
    pub function: String,
    pub function_name: Option<String>,
    pub self_type: Option<String>,
    pub impl_trait: Option<String>,
    pub in_closure: bool,
    pub in_macro: Option<String>,
    pub cfg_test: bool,
}

pub struct Site {
    pub call: Call,
    pub decl: DeclKey,
}

/// An access call whose receiver type is unknown. `name` is the receiver's terminal name.
pub struct Pending {
    pub call: Call,
    pub name: Option<String>,
}

#[derive(Default, Clone)]
pub struct FileCounts {
    pub access_calls: u64,
    pub resolved_other: u64,
    pub macro_parsed: u64,
    pub macro_unparsed: u64,
    pub macro_definitions: u64,
    pub constructor_calls: u64,
}

#[derive(Default)]
pub struct Collected {
    pub decls: BTreeMap<DeclKey, Decl>,
    pub sites: Vec<Site>,
    pub pending: Vec<Pending>,
    /// Access calls whose receiver resolved to something that is not a reported map.
    pub other: Vec<Call>,
    pub counts: Vec<FileCounts>,
}

struct CtorInfo {
    occ: MapOcc,
    hasher: &'static str,
    method: String,
    text: String,
}

struct Scanner<'a> {
    ix: &'a Index,
    out: &'a mut Collected,
    file: usize,
    module: Vec<String>,
    /// Path segments below the module: type and function names.
    names: Vec<String>,
    fn_names: Vec<String>,
    /// (canonical self type or the type as written, trait as written)
    impls: Vec<(Option<String>, Option<String>, Option<String>)>,
    generics: Vec<Vec<String>>,
    /// Defaults of the generic parameters of the struct or alias being declared.
    defaults: Vec<Vec<(String, syn::Type)>>,
    /// Resolution scopes of the enclosing function bodies that declare items or imports.
    body_scopes: Vec<String>,
    scopes: Vec<HashMap<String, Ty>>,
    closure_depth: usize,
    cfg_test: usize,
    macros: Vec<String>,
    decl_ctx: Vec<(&'static str, String)>,
    ctors: HashMap<DeclKey, CtorInfo>,
}

pub fn scan(ix: &Index) -> Collected {
    let mut out = Collected { counts: vec![FileCounts::default(); ix.files.len()], ..Default::default() };
    for (i, f) in ix.files.iter().enumerate() {
        let Some(ast) = &f.ast else { continue };
        let module = f.entry.module.clone();
        let cfg_test = (1..=module.len()).filter(|n| ix.cfg_test_modules.contains(&module[..*n].join("::"))).count();
        let mut s = Scanner {
            ix,
            out: &mut out,
            file: i,
            module,
            names: Vec::new(),
            fn_names: Vec::new(),
            impls: Vec::new(),
            generics: Vec::new(),
            defaults: Vec::new(),
            body_scopes: Vec::new(),
            scopes: Vec::new(),
            closure_depth: 0,
            cfg_test,
            macros: Vec::new(),
            decl_ctx: Vec::new(),
            ctors: HashMap::new(),
        };
        s.visit_file(ast);
    }
    out
}

fn pat_ident(p: &syn::Pat) -> Option<String> {
    match p {
        syn::Pat::Ident(i) => Some(i.ident.to_string()),
        syn::Pat::Paren(p) => pat_ident(&p.pat),
        syn::Pat::Reference(r) => pat_ident(&r.pat),
        _ => None,
    }
}

/// The receiver's terminal name: the last named field or the variable, after looking through
/// parentheses, `&`, `*`, `?`, `.await` and the calls in `TRANSPARENT_CALLS`.
pub fn terminal_name(e: &syn::Expr) -> Option<String> {
    match e {
        syn::Expr::Paren(p) => terminal_name(&p.expr),
        syn::Expr::Group(g) => terminal_name(&g.expr),
        syn::Expr::Reference(r) => terminal_name(&r.expr),
        syn::Expr::Unary(u) if matches!(u.op, syn::UnOp::Deref(_)) => terminal_name(&u.expr),
        syn::Expr::Try(t) => terminal_name(&t.expr),
        syn::Expr::Await(a) => terminal_name(&a.base),
        syn::Expr::MethodCall(m) if TRANSPARENT_CALLS.contains(&m.method.to_string().as_str()) => {
            terminal_name(&m.receiver)
        }
        syn::Expr::Field(f) => match &f.member {
            syn::Member::Named(i) => Some(i.to_string()),
            syn::Member::Unnamed(_) => None,
        },
        syn::Expr::Path(p) if p.qself.is_none() && p.path.segments.len() == 1 => {
            let n = p.path.segments[0].ident.to_string();
            if n == "self" {
                None
            } else {
                Some(n)
            }
        }
        _ => None,
    }
}

impl Scanner<'_> {
    fn cx(&self) -> TyCx {
        TyCx {
            module: self.scope(),
            file: self.file,
            generics: self.generics.iter().flatten().cloned().collect(),
            defaults: self.defaults.iter().flatten().cloned().collect(),
            self_ty: self.impls.last().and_then(|i| i.0.clone()),
            alias: false,
        }
    }

    /// Where names are resolved: the innermost function-body scope, else the module.
    fn scope(&self) -> String {
        match self.body_scopes.last() {
            Some(s) => s.clone(),
            None => self.module.join("::"),
        }
    }

    fn scope_path(&self) -> String {
        let mut p = self.module.clone();
        p.extend(self.names.iter().cloned());
        p.join("::")
    }

    fn counts(&mut self) -> &mut FileCounts {
        &mut self.out.counts[self.file]
    }

    fn bind(&mut self, name: String, ty: Ty) {
        if self.scopes.is_empty() {
            self.scopes.push(HashMap::new());
        }
        self.scopes.last_mut().unwrap().insert(name, ty);
    }

    fn lookup_var(&self, name: &str) -> Option<&Ty> {
        self.scopes.iter().rev().find_map(|s| s.get(name))
    }

    fn with_ctx<F: FnOnce(&mut Self)>(&mut self, kind: &'static str, name: String, f: F) {
        self.decl_ctx.push((kind, name));
        f(self);
        self.decl_ctx.pop();
    }

    fn decl_names(&self, kind: &'static str, ident: &str) -> (String, String) {
        let scope = self.scope_path();
        match kind {
            KIND_FIELD => (format!("{}::{ident}", self.names.join("::")), format!("{scope}::{ident}")),
            KIND_RETURN | KIND_OTHER | KIND_EXPR => (self.names.last().cloned().unwrap_or_default(), scope),
            _ => (ident.to_string(), format!("{scope}::{ident}")),
        }
    }

    fn emit_decl(&mut self, key: DeclKey, kind: &'static str, ident: &str, occ: &MapOcc, type_text: String, evidence: String, hasher: &'static str) {
        let (name, path) = self.decl_names(kind, ident);
        let cfg_test = self.cfg_test > 0;
        self.out.decls.entry(key).or_insert(Decl {
            kind,
            ident: ident.to_string(),
            name,
            path,
            set: occ.set,
            key_type: occ.key.clone(),
            hasher,
            type_text,
            via_alias: occ.via_alias.clone(),
            evidence,
            cfg_test,
        });
    }

    /// Makes sure a constructor call that a binding or a site refers to has a declaration.
    fn ensure_ctor_decl(&mut self, key: &DeclKey, local: Option<&str>) {
        if let Some(d) = self.out.decls.get(key) {
            if let (Some(name), true) = (local, d.kind == KIND_OTHER || d.kind == KIND_EXPR) {
                let (n, p) = self.decl_names(KIND_LOCAL, name);
                let d = self.out.decls.get_mut(key).unwrap();
                d.kind = KIND_LOCAL;
                d.ident = name.to_string();
                d.name = n;
                d.path = p;
            }
            return;
        }
        let Some(c) = self.ctors.get(key) else { return };
        let (occ, hasher, text, evidence) = (c.occ.clone(), c.hasher, c.text.clone(), format!("constructor:{}", c.method));
        match local {
            Some(name) => self.emit_decl(key.clone(), KIND_LOCAL, name, &occ, text, evidence, hasher),
            None => self.emit_decl(key.clone(), KIND_EXPR, "", &occ, text, evidence, hasher),
        }
    }

    // ---- patterns --------------------------------------------------------------------------

    fn bind_pat(&mut self, pat: &syn::Pat, ty: Ty) {
        match pat {
            syn::Pat::Ident(i) => {
                self.bind(i.ident.to_string(), ty);
                if let Some((_, sub)) = &i.subpat {
                    self.bind_pat(sub, Ty::Unknown);
                }
            }
            syn::Pat::Reference(r) => {
                let inner = match ty {
                    Ty::Ptr(i) => *i,
                    other => other,
                };
                self.bind_pat(&r.pat, inner);
            }
            syn::Pat::Paren(p) => self.bind_pat(&p.pat, ty),
            syn::Pat::Type(pt) => {
                let t = self.ix.ty_of(&self.cx(), &pt.ty, 0, None);
                self.bind_pat(&pt.pat, t);
            }
            syn::Pat::TupleStruct(ts) => {
                let last = ts.path.segments.last().map(|s| s.ident.to_string()).unwrap_or_default();
                let ty = ty.peel();
                let inner = match &ty {
                    Ty::Opt(i) if (last == "Some" || last == "Ok") && ts.elems.len() == 1 => Some((**i).clone()),
                    _ => None,
                };
                let path = if inner.is_none() { self.local_path(&ts.path) } else { None };
                for (n, e) in ts.elems.iter().enumerate() {
                    let t = match (&inner, &path) {
                        (Some(i), _) if n == 0 => i.clone(),
                        (None, Some(p)) => self.pattern_field(p, &ty, &n.to_string()),
                        _ => Ty::Unknown,
                    };
                    self.bind_pat(e, t);
                }
            }
            syn::Pat::Struct(ps) => {
                let ty = ty.peel();
                // The pattern's own path names the struct or the enum variant; without one that
                // resolves, the scrutinee's type does.
                let path = self.local_path(&ps.path).or(match &ty {
                    Ty::Named(p, _) => Some(p.clone()),
                    _ => None,
                });
                for f in &ps.fields {
                    let name = match &f.member {
                        syn::Member::Named(i) => i.to_string(),
                        syn::Member::Unnamed(i) => i.index.to_string(),
                    };
                    let t = match &path {
                        Some(p) => self.pattern_field(p, &ty, &name),
                        None => Ty::Unknown,
                    };
                    self.bind_pat(&f.pat, t);
                }
            }
            syn::Pat::Tuple(t) => {
                let elems = match ty.peel() {
                    Ty::Tuple(e) if e.len() == t.elems.len() => e,
                    _ => Vec::new(),
                };
                for (n, e) in t.elems.iter().enumerate() {
                    self.bind_pat(e, elems.get(n).cloned().unwrap_or(Ty::Unknown));
                }
            }
            syn::Pat::Slice(s) => s.elems.iter().for_each(|e| self.bind_pat(e, Ty::Unknown)),
            syn::Pat::Or(o) => o.cases.iter().for_each(|c| self.bind_pat(c, ty.clone())),
            _ => {}
        }
    }

    /// The type of field `name` of the struct or enum variant a pattern names.
    fn pattern_field(&self, path: &str, scrutinee: &Ty, name: &str) -> Ty {
        if self.ix.structs.contains_key(path) {
            let args: &[Ty] = match scrutinee {
                Ty::Named(p, a) if p == path => a,
                _ => &[],
            };
            return self.ix.field_ty(path, args, name);
        }
        self.ix.variant_field_ty(path, name).unwrap_or(Ty::Unknown)
    }

    // ---- expressions -----------------------------------------------------------------------

    /// A call such as `HashMap::new()`: `Some(Map)` for a default-hasher constructor,
    /// `Some(Other)` for a constructor that takes a hasher, `None` when it is not one.
    fn ctor(&mut self, call: &syn::ExprCall) -> Option<Ty> {
        let syn::Expr::Path(ep) = &*call.func else { return None };
        let method = ep.path.segments.last()?.ident.to_string();
        let tp = match &ep.qself {
            // `<HashMap<K, V>>::new()`
            Some(q) => match &*q.ty {
                syn::Type::Path(tp) if q.position == 0 && ep.path.segments.len() == 1 && tp.qself.is_none() => {
                    tp.clone()
                }
                _ => return None,
            },
            None => {
                if ep.path.segments.len() < 2 {
                    return None;
                }
                let mut prefix = ep.path.clone();
                prefix.segments.pop();
                prefix.segments.pop_punct();
                syn::TypePath { qself: None, path: prefix }
            }
        };
        let explicit = !type_args(tp.path.segments.last()?).is_empty();
        match self.ix.map_class(&self.cx(), &tp, 0) {
            MapClass::NotMap => None,
            MapClass::NonDefault => Some(Ty::Other),
            MapClass::Default(occ) => {
                let hasher = match method.as_str() {
                    "new" | "with_capacity" | "from" => occ.hasher,
                    "default" | "from_iter" => {
                        if explicit || occ.via_alias.is_some() {
                            occ.hasher
                        } else {
                            "inferred"
                        }
                    }
                    "with_hasher" | "with_capacity_and_hasher" => return Some(Ty::Other),
                    _ => return None,
                };
                let key = key_of(self.file, &tp.path);
                let set = occ.set;
                self.ctors.entry(key.clone()).or_insert_with(|| CtorInfo { occ, hasher, method, text: text(call) });
                Some(Ty::Map { decl: key, set, value: boxed(if set { Ty::Other } else { Ty::Unknown }) })
            }
        }
    }

    fn infer(&mut self, e: &syn::Expr) -> Ty {
        match e {
            syn::Expr::Paren(p) => self.infer(&p.expr),
            syn::Expr::Group(g) => self.infer(&g.expr),
            syn::Expr::Reference(r) => Ty::Ptr(boxed(self.infer(&r.expr))),
            syn::Expr::Unary(u) if matches!(u.op, syn::UnOp::Deref(_)) => match self.infer(&u.expr) {
                Ty::Ptr(i) | Ty::LockRes(i) => *i,
                other => other,
            },
            syn::Expr::Try(t) => match self.infer(&t.expr) {
                Ty::Opt(i) => *i,
                Ty::LockRes(i) => Ty::Ptr(i),
                _ => Ty::Unknown,
            },
            syn::Expr::Await(a) => self.infer(&a.base),
            syn::Expr::Cast(c) => self.ix.ty_of(&self.cx(), &c.ty, 0, None),
            syn::Expr::Lit(_) => Ty::Other,
            syn::Expr::Path(p) => self.infer_path(p),
            syn::Expr::Field(f) => {
                let name = match &f.member {
                    syn::Member::Named(i) => i.to_string(),
                    syn::Member::Unnamed(i) => i.index.to_string(),
                };
                match self.infer(&f.base).peel() {
                    Ty::Named(p, args) => self.ix.field_ty(&p, &args, &name),
                    Ty::Tuple(mut elems) => match name.parse::<usize>() {
                        Ok(i) if i < elems.len() => elems.swap_remove(i),
                        _ => Ty::Unknown,
                    },
                    _ => Ty::Unknown,
                }
            }
            syn::Expr::Index(i) => match self.infer(&i.expr).peel() {
                Ty::Seq(t) => *t,
                Ty::Map { value, set: false, .. } | Ty::OtherMap(value) => *value,
                _ => Ty::Unknown,
            },
            syn::Expr::Tuple(t) if !t.elems.is_empty() => Ty::Tuple(t.elems.iter().map(|e| self.infer(e)).collect()),
            syn::Expr::Struct(s) => self.named_from_path(&s.path),
            syn::Expr::Block(b) => self.infer_block(&b.block),
            syn::Expr::Match(m) => {
                // The first arm whose value resolves gives the type (all arms have one type).
                let scrutinee = self.infer(&m.expr);
                for arm in &m.arms {
                    self.scopes.push(HashMap::new());
                    self.bind_pat(&arm.pat, scrutinee.clone());
                    let t = self.infer(&arm.body);
                    self.scopes.pop();
                    if !matches!(t, Ty::Unknown | Ty::Other) {
                        return t;
                    }
                }
                Ty::Unknown
            }
            syn::Expr::If(i) => {
                self.scopes.push(HashMap::new());
                if let syn::Expr::Let(l) = &*i.cond {
                    let t = self.infer(&l.expr);
                    self.bind_pat(&l.pat, t);
                }
                let t = self.infer_block(&i.then_branch);
                self.scopes.pop();
                match (&t, &i.else_branch) {
                    (Ty::Unknown | Ty::Other, Some((_, e))) => self.infer(e),
                    _ => t,
                }
            }
            syn::Expr::Call(c) => self.infer_call(c),
            syn::Expr::MethodCall(m) => {
                let recv = self.infer(&m.receiver);
                self.method_ty(recv, m)
            }
            _ => Ty::Unknown,
        }
    }

    /// A block that is a single tail expression has that expression's type.
    fn infer_block(&mut self, b: &syn::Block) -> Ty {
        match b.stmts.as_slice() {
            [syn::Stmt::Expr(e, None)] => self.infer(e),
            _ => Ty::Unknown,
        }
    }

    fn local_path(&self, path: &syn::Path) -> Option<String> {
        let segs = seg_names(path);
        if segs[0] == "Self" {
            let me = self.impls.last().and_then(|i| i.0.clone())?;
            let mut all = vec![me];
            all.extend(segs[1..].iter().cloned());
            return Some(all.join("::"));
        }
        match self.ix.resolve(&self.scope(), &segs) {
            Res::Local(p) => Some(p),
            Res::Extern(_) => None,
        }
    }

    fn named_from_path(&self, path: &syn::Path) -> Ty {
        match self.local_path(path) {
            Some(p) if self.ix.structs.contains_key(&p) || self.ix.enums.contains_key(&p) => Ty::Named(p, Vec::new()),
            _ => Ty::Unknown,
        }
    }

    fn infer_path(&mut self, p: &syn::ExprPath) -> Ty {
        if p.qself.is_some() || p.path.segments.is_empty() {
            return Ty::Unknown;
        }
        if p.path.segments.len() == 1 {
            if let Some(t) = self.lookup_var(&p.path.segments[0].ident.to_string()) {
                return t.clone();
            }
        }
        match self.local_path(&p.path) {
            Some(path) => match self.ix.statics.get(&path) {
                Some(s) => self.ix.ty_of(&s.cx, &s.ty, 0, None),
                None => Ty::Unknown,
            },
            None => Ty::Unknown,
        }
    }

    fn infer_call(&mut self, c: &syn::ExprCall) -> Ty {
        if let Some(t) = self.ctor(c) {
            return t;
        }
        let syn::Expr::Path(ep) = &*c.func else { return Ty::Unknown };
        if ep.qself.is_some() || ep.path.segments.is_empty() {
            return Ty::Unknown;
        }
        let segs = seg_names(&ep.path);
        let arg0 = |this: &mut Self| match c.args.first() {
            Some(a) => this.infer(a),
            None => Ty::Unknown,
        };
        if segs.len() == 1 && (segs[0] == "Some" || segs[0] == "Ok") && self.lookup_var(&segs[0]).is_none() {
            return Ty::Opt(boxed(arg0(self)));
        }
        if segs.len() >= 2 && matches!(segs[segs.len() - 1].as_str(), "new" | "from" | "pin") {
            if let Res::Extern(resolved) = self.ix.resolve(&self.scope(), &segs[..segs.len() - 1]) {
                let owner = resolved.rsplit("::").next().unwrap_or(&resolved);
                if PTR_NAMES.contains(&owner) {
                    return Ty::Ptr(boxed(arg0(self)));
                } else if LOCK_NAMES.contains(&owner) {
                    return Ty::Lock(boxed(arg0(self)));
                } else if ONCE_NAMES.contains(&owner) {
                    return Ty::Once(boxed(Ty::Unknown));
                }
            }
        }
        let Some(path) = self.local_path(&ep.path) else {
            // `T::new()` and the like on a type from outside the scanned tree build a `T`,
            // which is not a std map (those were handled above).
            let conventional = segs.len() >= 2 && EXTERN_CTORS.contains(&segs[segs.len() - 1].as_str());
            return if conventional && segs[0] != "Self" { Ty::Other } else { Ty::Unknown };
        };
        if let Some(f) = self.ix.fns.get(&path) {
            return self.ix.ret_ty(f);
        }
        if let Some((owner, method)) = path.rsplit_once("::") {
            if let Some(f) = self.ix.methods.get(owner).and_then(|m| m.get(method)) {
                return self.ix.ret_ty(f);
            }
        }
        if self.ix.structs.contains_key(&path) {
            return Ty::Named(path, Vec::new());
        }
        Ty::Unknown
    }

    fn method_ty(&mut self, recv: Ty, mc: &syn::ExprMethodCall) -> Ty {
        let m = mc.method.to_string();
        let m = m.as_str();
        if m == "collect" {
            if let Some(tf) = &mc.turbofish {
                for a in &tf.args {
                    if let syn::GenericArgument::Type(t) = a {
                        return self.ix.ty_of(&self.cx(), t, 0, None);
                    }
                }
            }
            return Ty::Unknown;
        }
        // A lock result absorbs the call that unwraps it; anything else sees the guard.
        let recv = match recv {
            Ty::LockRes(i) => {
                if UNWRAP.contains(&m) || m == "map_err" {
                    return Ty::LockRes(i);
                }
                Ty::Ptr(i)
            }
            other => other,
        };
        match recv.clone().peel() {
            Ty::Unknown => Ty::Unknown,
            Ty::Named(p, _) => {
                if let Some(f) = self.ix.methods.get(&p).and_then(|ms| ms.get(m)) {
                    return self.ix.ret_ty(f);
                }
                if let Some(d) = self.ix.derefs.get(&p) {
                    let target = self.ix.ty_of(&d.cx, &d.ty, 0, None);
                    if !matches!(&target, Ty::Named(t, _) if *t == p) {
                        return self.method_ty(target, mc);
                    }
                }
                if IDENTITY.contains(&m) {
                    recv
                } else {
                    Ty::Unknown
                }
            }
            Ty::Opt(t) => {
                if UNWRAP.contains(&m) || OPT_INNER.contains(&m) {
                    *t
                } else if OPT_KEEP.contains(&m) || IDENTITY.contains(&m) {
                    Ty::Opt(t)
                } else {
                    Ty::Unknown
                }
            }
            Ty::Lock(t) => {
                if LOCK_CALLS.contains(&m) {
                    Ty::LockRes(t)
                } else if IDENTITY.contains(&m) {
                    recv
                } else {
                    Ty::Unknown
                }
            }
            Ty::Once(t) => match m {
                "get" | "get_mut" | "into_inner" | "take" => Ty::Opt(t),
                "get_or_init" | "get_or_try_init" | "wait" | "get_mut_or_init" => Ty::LockRes(t),
                _ if IDENTITY.contains(&m) => recv,
                _ => Ty::Unknown,
            },
            Ty::Seq(t) => {
                if SEQ_OPT.contains(&m) {
                    Ty::Opt(t)
                } else if TO_ITER.contains(&m) {
                    Ty::Iter(t)
                } else if IDENTITY.contains(&m) {
                    recv
                } else {
                    Ty::Unknown
                }
            }
            Ty::Iter(t) => {
                if ITER_OPT.contains(&m) {
                    Ty::Opt(t)
                } else if ITER_KEEP.contains(&m) || IDENTITY.contains(&m) {
                    Ty::Iter(t)
                } else {
                    Ty::Unknown
                }
            }
            Ty::Map { value, set, .. } => match m {
                "get" | "get_mut" | "remove" if !set => Ty::Opt(value),
                "entry" if !set => Ty::Entry(value),
                "values" | "values_mut" | "into_values" if !set => Ty::Iter(value),
                _ if IDENTITY.contains(&m) => recv,
                _ => Ty::Unknown,
            },
            Ty::Entry(v) => {
                if ENTRY_VALUE.contains(&m) {
                    *v
                } else if m == "and_modify" {
                    Ty::Entry(v)
                } else {
                    Ty::Unknown
                }
            }
            Ty::OtherMap(value) => match m {
                "get" | "get_mut" | "remove" => Ty::Opt(value),
                "entry" => Ty::Entry(value),
                "values" | "values_mut" | "into_values" => Ty::Iter(value),
                _ if IDENTITY.contains(&m) => recv,
                _ => Ty::Unknown,
            },
            Ty::Other | Ty::Tuple(_) | Ty::StdRandomState => Ty::Unknown,
            Ty::Ptr(_) | Ty::LockRes(_) => Ty::Unknown,
        }
    }

    fn call_info(&self, mc: &syn::ExprMethodCall) -> Call {
        let at = mc.method.span().start();
        let imp = self.impls.last();
        Call {
            file: self.file,
            line: at.line,
            col: at.column + 1,
            expr_line: mc.receiver.span().start().line,
            method: mc.method.to_string(),
            receiver: text(&*mc.receiver),
            function: self.scope_path(),
            function_name: self.fn_names.last().cloned(),
            self_type: imp.and_then(|i| i.0.clone().or_else(|| i.1.clone())),
            impl_trait: imp.and_then(|i| i.2.clone()),
            in_closure: self.closure_depth > 0,
            in_macro: self.macros.last().cloned(),
            cfg_test: self.cfg_test > 0,
        }
    }

    fn record_access(&mut self, mc: &syn::ExprMethodCall, ty: Ty, depth: u32) {
        let method = mc.method.to_string();
        match ty.peel() {
            Ty::Map { decl, set, .. } => {
                let valid = if set { SET_ACCESS } else { MAP_ACCESS };
                if valid.contains(&method.as_str()) {
                    self.ensure_ctor_decl(&decl, None);
                    let call = self.call_info(mc);
                    self.out.sites.push(Site { call, decl });
                } else {
                    self.push_other(mc);
                }
            }
            Ty::Unknown => self.push_pending(mc),
            Ty::Named(p, _) => {
                if self.ix.methods.get(&p).is_some_and(|ms| ms.contains_key(&method)) {
                    self.push_other(mc);
                } else if let (Some(d), true) = (self.ix.derefs.get(&p), depth < 4) {
                    let target = self.ix.ty_of(&d.cx, &d.ty, 0, None);
                    self.record_access(mc, target, depth + 1);
                } else {
                    self.push_pending(mc);
                }
            }
            _ => self.push_other(mc),
        }
    }

    fn push_other(&mut self, mc: &syn::ExprMethodCall) {
        self.counts().resolved_other += 1;
        let call = self.call_info(mc);
        self.out.other.push(call);
    }

    fn push_pending(&mut self, mc: &syn::ExprMethodCall) {
        let call = self.call_info(mc);
        self.out.pending.push(Pending { call, name: terminal_name(&mc.receiver) });
    }

    // ---- functions -------------------------------------------------------------------------

    fn enter_fn(&mut self, attrs: &[syn::Attribute], sig: &syn::Signature, block: Option<&syn::Block>) {
        let test = is_cfg_test(attrs);
        if test {
            self.cfg_test += 1;
        }
        self.names.push(sig.ident.to_string());
        self.fn_names.push(sig.ident.to_string());
        self.generics.push(generic_names(&sig.generics));
        let body = body_scope(&self.scope(), &sig.ident);
        let has_body_scope = self.ix.modules.contains_key(&body);
        if has_body_scope {
            self.body_scopes.push(body);
        }
        let saved_scopes = std::mem::take(&mut self.scopes);
        let saved_closure = std::mem::replace(&mut self.closure_depth, 0);
        self.scopes.push(HashMap::new());

        self.with_ctx(KIND_OTHER, String::new(), |s| s.visit_generics(&sig.generics));
        for arg in &sig.inputs {
            match arg {
                syn::FnArg::Receiver(r) => {
                    if r.colon_token.is_some() {
                        self.with_ctx(KIND_PARAM, "self".to_string(), |s| s.visit_type(&r.ty));
                    }
                    let t = self.ix.ty_of(&self.cx(), &r.ty, 0, None);
                    self.bind("self".to_string(), t);
                }
                syn::FnArg::Typed(pt) => {
                    let name = pat_ident(&pt.pat).unwrap_or_else(|| "_".to_string());
                    self.with_ctx(KIND_PARAM, name, |s| s.visit_type(&pt.ty));
                    let t = self.ix.ty_of(&self.cx(), &pt.ty, 0, None);
                    self.bind_pat(&pt.pat, t);
                }
            }
        }
        if let syn::ReturnType::Type(_, t) = &sig.output {
            self.with_ctx(KIND_RETURN, String::new(), |s| s.visit_type(t));
        }
        if let Some(b) = block {
            self.visit_block(b);
        }

        self.scopes = saved_scopes;
        self.closure_depth = saved_closure;
        if has_body_scope {
            self.body_scopes.pop();
        }
        self.generics.pop();
        self.fn_names.pop();
        self.names.pop();
        if test {
            self.cfg_test -= 1;
        }
    }

    fn fields(&mut self, fields: &syn::Fields) {
        for (i, f) in fields.iter().enumerate() {
            let name = f.ident.as_ref().map(|i| i.to_string()).unwrap_or_else(|| i.to_string());
            self.with_ctx(KIND_FIELD, name, |s| s.visit_type(&f.ty));
        }
    }
}

impl<'ast> Visit<'ast> for Scanner<'_> {
    fn visit_item_mod(&mut self, m: &'ast syn::ItemMod) {
        let test = is_cfg_test(&m.attrs);
        if test {
            self.cfg_test += 1;
        }
        self.module.push(m.ident.to_string());
        let saved = std::mem::take(&mut self.names);
        let saved_bodies = std::mem::take(&mut self.body_scopes);
        visit::visit_item_mod(self, m);
        self.body_scopes = saved_bodies;
        self.names = saved;
        self.module.pop();
        if test {
            self.cfg_test -= 1;
        }
    }

    fn visit_item_struct(&mut self, s: &'ast syn::ItemStruct) {
        self.names.push(s.ident.to_string());
        self.generics.push(generic_names(&s.generics));
        self.defaults.push(generic_defaults(&s.generics));
        self.with_ctx(KIND_OTHER, String::new(), |this| this.visit_generics(&s.generics));
        self.fields(&s.fields);
        self.defaults.pop();
        self.generics.pop();
        self.names.pop();
    }

    fn visit_item_enum(&mut self, e: &'ast syn::ItemEnum) {
        self.names.push(e.ident.to_string());
        self.generics.push(generic_names(&e.generics));
        self.with_ctx(KIND_OTHER, String::new(), |this| this.visit_generics(&e.generics));
        for v in &e.variants {
            self.names.push(v.ident.to_string());
            self.fields(&v.fields);
            self.names.pop();
        }
        self.generics.pop();
        self.names.pop();
    }

    fn visit_item_union(&mut self, u: &'ast syn::ItemUnion) {
        self.names.push(u.ident.to_string());
        for f in &u.fields.named {
            let name = f.ident.as_ref().map(|i| i.to_string()).unwrap_or_default();
            self.with_ctx(KIND_FIELD, name, |s| s.visit_type(&f.ty));
        }
        self.names.pop();
    }

    fn visit_item_type(&mut self, t: &'ast syn::ItemType) {
        self.generics.push(generic_names(&t.generics));
        self.defaults.push(generic_defaults(&t.generics));
        self.with_ctx(KIND_ALIAS, t.ident.to_string(), |s| s.visit_type(&t.ty));
        self.defaults.pop();
        self.generics.pop();
    }

    fn visit_item_static(&mut self, s: &'ast syn::ItemStatic) {
        self.with_ctx(KIND_STATIC, s.ident.to_string(), |this| this.visit_type(&s.ty));
        self.visit_expr(&s.expr);
    }

    fn visit_item_const(&mut self, c: &'ast syn::ItemConst) {
        self.with_ctx(KIND_CONST, c.ident.to_string(), |this| this.visit_type(&c.ty));
        self.visit_expr(&c.expr);
    }

    fn visit_impl_item_const(&mut self, c: &'ast syn::ImplItemConst) {
        self.with_ctx(KIND_CONST, c.ident.to_string(), |this| this.visit_type(&c.ty));
        self.visit_expr(&c.expr);
    }

    fn visit_item_impl(&mut self, i: &'ast syn::ItemImpl) {
        let test = is_cfg_test(&i.attrs);
        if test {
            self.cfg_test += 1;
        }
        let canonical = self.ix.impl_self(&self.scope(), &i.self_ty);
        let written = text(&*i.self_ty);
        let short = match &canonical {
            Some(c) => c.rsplit("::").next().unwrap_or(c).to_string(),
            None => written.clone(),
        };
        let trait_ = i.trait_.as_ref().map(|(_, p, _)| text(p));
        self.generics.push(generic_names(&i.generics));
        self.impls.push((canonical, Some(written), trait_));
        self.names.push(short);
        visit::visit_item_impl(self, i);
        self.names.pop();
        self.impls.pop();
        self.generics.pop();
        if test {
            self.cfg_test -= 1;
        }
    }

    fn visit_item_trait(&mut self, t: &'ast syn::ItemTrait) {
        self.generics.push(generic_names(&t.generics));
        self.impls.push((None, None, None));
        self.names.push(t.ident.to_string());
        visit::visit_item_trait(self, t);
        self.names.pop();
        self.impls.pop();
        self.generics.pop();
    }

    fn visit_item_fn(&mut self, f: &'ast syn::ItemFn) {
        self.enter_fn(&f.attrs, &f.sig, Some(&f.block));
    }

    fn visit_impl_item_fn(&mut self, f: &'ast syn::ImplItemFn) {
        self.enter_fn(&f.attrs, &f.sig, Some(&f.block));
    }

    fn visit_trait_item_fn(&mut self, f: &'ast syn::TraitItemFn) {
        self.enter_fn(&f.attrs, &f.sig, f.default.as_ref());
    }

    fn visit_item_macro(&mut self, m: &'ast syn::ItemMacro) {
        if m.ident.is_some() {
            self.counts().macro_definitions += 1;
        } else {
            self.visit_macro(&m.mac);
        }
    }

    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        // Arguments that parse as expressions separated by `,` (or by `;`, as in `vec![x; n]`)
        // are scanned like any other expression. Everything else is counted and skipped.
        let parsed = mac
            .parse_body_with(Punctuated::<syn::Expr, syn::Token![,]>::parse_terminated)
            .map(|p| p.into_iter().collect::<Vec<_>>())
            .or_else(|_| {
                mac.parse_body_with(Punctuated::<syn::Expr, syn::Token![;]>::parse_terminated)
                    .map(|p| p.into_iter().collect::<Vec<_>>())
            });
        match parsed {
            Ok(exprs) => {
                self.counts().macro_parsed += 1;
                let name = mac.path.segments.last().map(|s| s.ident.to_string()).unwrap_or_default();
                self.macros.push(name);
                for e in &exprs {
                    Visit::visit_expr(self, e);
                }
                self.macros.pop();
            }
            Err(_) => self.counts().macro_unparsed += 1,
        }
    }

    fn visit_type_path(&mut self, tp: &'ast syn::TypePath) {
        if let MapClass::Default(occ) = self.ix.map_class(&self.cx(), tp, 0) {
            let key = key_of(self.file, &tp.path);
            let (kind, ident) = self.decl_ctx.last().cloned().unwrap_or((KIND_OTHER, String::new()));
            let hasher = occ.hasher;
            self.emit_decl(key, kind, &ident, &occ, text(tp), "type".to_string(), hasher);
        }
        // Types nested in a declaration's type keep the declaration's kind and name; types
        // written inside expressions of a generic argument do not occur.
        visit::visit_type_path(self, tp);
    }

    fn visit_block(&mut self, b: &'ast syn::Block) {
        self.scopes.push(HashMap::new());
        visit::visit_block(self, b);
        self.scopes.pop();
    }

    fn visit_local(&mut self, l: &'ast syn::Local) {
        if let Some(init) = &l.init {
            self.visit_expr(&init.expr);
            if let Some((_, d)) = &init.diverge {
                self.visit_expr(d);
            }
        }
        let (pat, ann) = match &l.pat {
            syn::Pat::Type(pt) => (&*pt.pat, Some(&*pt.ty)),
            p => (p, None),
        };
        let name = pat_ident(pat);
        let ty = if let Some(a) = ann {
            self.with_ctx(KIND_LOCAL, name.clone().unwrap_or_else(|| "_".to_string()), |s| s.visit_type(a));
            self.ix.ty_of(&self.cx(), a, 0, None)
        } else if let Some(init) = &l.init {
            let t = self.infer(&init.expr);
            if let (Some(n), Some(k)) = (&name, t.first_map_key().cloned()) {
                // A map created by the initializer itself (a constructor call or a turbofish
                // type) is this local's declaration.
                let (s, e) = (init.expr.span().start(), init.expr.span().end());
                let pos = (k.line, k.col - 1);
                if k.file == self.file && pos >= (s.line, s.column) && pos < (e.line, e.column) {
                    self.ensure_ctor_decl(&k, Some(n));
                }
            }
            t
        } else {
            Ty::Unknown
        };
        self.bind_pat(pat, ty);
    }

    fn visit_expr_closure(&mut self, c: &'ast syn::ExprClosure) {
        self.scopes.push(HashMap::new());
        for p in &c.inputs {
            if let syn::Pat::Type(pt) = p {
                let name = pat_ident(&pt.pat).unwrap_or_else(|| "_".to_string());
                self.with_ctx(KIND_PARAM, name, |s| s.visit_type(&pt.ty));
            }
            self.bind_pat(p, Ty::Unknown);
        }
        if let syn::ReturnType::Type(_, t) = &c.output {
            self.with_ctx(KIND_OTHER, String::new(), |s| s.visit_type(t));
        }
        self.closure_depth += 1;
        self.visit_expr(&c.body);
        self.closure_depth -= 1;
        self.scopes.pop();
    }

    fn visit_expr_let(&mut self, l: &'ast syn::ExprLet) {
        self.visit_expr(&l.expr);
        let t = self.infer(&l.expr);
        self.bind_pat(&l.pat, t);
    }

    fn visit_expr_if(&mut self, i: &'ast syn::ExprIf) {
        // Bindings of `if let` live in the condition and the then-block.
        self.scopes.push(HashMap::new());
        self.visit_expr(&i.cond);
        self.visit_block(&i.then_branch);
        self.scopes.pop();
        if let Some((_, e)) = &i.else_branch {
            self.visit_expr(e);
        }
    }

    fn visit_expr_while(&mut self, w: &'ast syn::ExprWhile) {
        self.scopes.push(HashMap::new());
        self.visit_expr(&w.cond);
        self.visit_block(&w.body);
        self.scopes.pop();
    }

    fn visit_expr_for_loop(&mut self, f: &'ast syn::ExprForLoop) {
        self.visit_expr(&f.expr);
        let elem = match self.infer(&f.expr).peel() {
            Ty::Seq(t) | Ty::Iter(t) => *t,
            _ => Ty::Unknown,
        };
        self.scopes.push(HashMap::new());
        self.bind_pat(&f.pat, elem);
        self.visit_block(&f.body);
        self.scopes.pop();
    }

    fn visit_expr_match(&mut self, m: &'ast syn::ExprMatch) {
        self.visit_expr(&m.expr);
        let scrutinee = self.infer(&m.expr);
        for arm in &m.arms {
            self.scopes.push(HashMap::new());
            self.bind_pat(&arm.pat, scrutinee.clone());
            if let Some((_, g)) = &arm.guard {
                self.visit_expr(g);
            }
            self.visit_expr(&arm.body);
            self.scopes.pop();
        }
    }

    fn visit_expr_assign(&mut self, a: &'ast syn::ExprAssign) {
        visit::visit_expr_assign(self, a);
        // `let m; m = HashMap::new();`: a variable with no known type learns it from the first
        // assignment that has one.
        let syn::Expr::Path(p) = &*a.left else { return };
        if p.qself.is_some() || p.path.segments.len() != 1 {
            return;
        }
        let name = p.path.segments[0].ident.to_string();
        if !matches!(self.lookup_var(&name), Some(Ty::Unknown)) {
            return;
        }
        let t = self.infer(&a.right);
        if matches!(t, Ty::Unknown) {
            return;
        }
        if let Some(k) = t.first_map_key().cloned() {
            let (s, e) = (a.right.span().start(), a.right.span().end());
            let pos = (k.line, k.col - 1);
            if k.file == self.file && pos >= (s.line, s.column) && pos < (e.line, e.column) {
                self.ensure_ctor_decl(&k, Some(&name));
            }
        }
        if let Some(scope) = self.scopes.iter_mut().rev().find(|s| s.contains_key(&name)) {
            scope.insert(name, t);
        }
    }

    fn visit_expr_call(&mut self, c: &'ast syn::ExprCall) {
        if matches!(self.ctor(c), Some(Ty::Map { .. })) {
            self.counts().constructor_calls += 1;
        }
        visit::visit_expr_call(self, c);
    }

    fn visit_expr_method_call(&mut self, mc: &'ast syn::ExprMethodCall) {
        if ACCESS.contains(&mc.method.to_string().as_str()) {
            self.counts().access_calls += 1;
            let t = self.infer(&mc.receiver);
            self.record_access(mc, t, 0);
        }
        visit::visit_expr_method_call(self, mc);
    }
}
