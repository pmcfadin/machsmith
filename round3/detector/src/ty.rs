//! The small type model the resolver works with. It is not Rust's type system: it tracks only
//! what is needed to follow a receiver expression to a map declaration.

/// Identifies a declaration: the position of the map type (or constructor call) as written.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DeclKey {
    pub file: usize,
    pub line: usize,
    /// 1-based, in characters.
    pub col: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Ty {
    /// Not resolved. An access on it goes to the `unattributed` test.
    Unknown,
    /// Resolved to something that is not a default-hasher std map.
    Other,
    /// A default-hasher `HashMap` (value type tracked) or `HashSet`.
    Map { decl: DeclKey, set: bool, value: Box<Ty> },
    /// `hash_map::Entry` of a map with this value type.
    Entry(Box<Ty>),
    /// Transparent for method calls: references, `Box`, `Arc`, `Rc`, lock guards, ...
    Ptr(Box<Ty>),
    /// `Option<T>` or `Result<T, _>`.
    Opt(Box<Ty>),
    /// `Mutex<T>`, `RwLock<T>`, `RefCell<T>`.
    Lock(Box<Ty>),
    /// What `lock()` and friends return: a guard, a `Result` of one or a future of one.
    LockRes(Box<Ty>),
    /// `OnceLock<T>`, `OnceCell<T>`.
    Once(Box<Ty>),
    /// `Vec<T>`, `VecDeque<T>`, slices, arrays.
    Seq(Box<Ty>),
    /// An iterator over `T`.
    Iter(Box<Ty>),
    /// A keyed map that is not a default-hasher std map (`BTreeMap`, a map with another hasher,
    /// ...), with its value type. Accesses on it are not reported.
    OtherMap(Box<Ty>),
    /// A tuple.
    Tuple(Vec<Ty>),
    /// std's `RandomState`, as a type argument.
    StdRandomState,
    /// A struct or enum defined in the scanned tree, by canonical path, with the types its
    /// generic parameters are bound to.
    Named(String, Vec<Ty>),
}

impl Ty {
    /// Removes the layers that are transparent for a method call.
    pub fn peel(self) -> Ty {
        let mut t = self;
        loop {
            match t {
                Ty::Ptr(i) | Ty::LockRes(i) => t = *i,
                other => return other,
            }
        }
    }

    /// The first map reached through wrapper layers (not through map values).
    pub fn first_map_key(&self) -> Option<&DeclKey> {
        match self {
            Ty::Map { decl, .. } => Some(decl),
            Ty::Ptr(i) | Ty::Opt(i) | Ty::Lock(i) | Ty::LockRes(i) | Ty::Once(i) | Ty::Seq(i) | Ty::Iter(i) => {
                i.first_map_key()
            }
            _ => None,
        }
    }
}

pub fn boxed(t: Ty) -> Box<Ty> {
    Box::new(t)
}
