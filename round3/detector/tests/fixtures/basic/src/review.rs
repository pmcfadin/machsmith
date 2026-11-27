use std::collections::hash_map::{DefaultHasher, RandomState};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::{BuildHasher, BuildHasherDefault, Hash};

type Fixed = BuildHasherDefault<DefaultHasher>;

// A hasher type parameter that defaults to RandomState.
pub type Gen<K, V, S = RandomState> = HashMap<K, V, S>; //~ map
pub type Bare<K, V, S> = HashMap<K, V, S>;

pub struct H {
    g: Gen<u8, u8>, //~ map
    fast: Gen<u8, u8, Fixed>,
    spelled: Bare<u8, u8, RandomState>, //~ map
}

pub struct Cache<K, V, S = RandomState> {
    map: HashMap<K, V, S>, //~ map
}

pub struct NoDefault<K, V, S> {
    map: HashMap<K, V, S>,
}

pub struct Users {
    slow: Cache<u8, u8>,
    fast: Cache<u8, u8, Fixed>,
}

impl H {
    pub fn touch(&self) -> bool {
        self.g.contains_key(&1) //~ site
            && self.fast.contains_key(&1)
            && self.spelled.contains_key(&1) //~ site
    }
}

impl Users {
    pub fn touch(&self) -> bool {
        self.slow.map.contains_key(&1) //~ site
            && self.fast.map.contains_key(&1)
    }
}

impl<K: Hash + Eq, V, S: BuildHasher> Cache<K, V, S> {
    pub fn has(&self, k: &K) -> bool {
        // Generic over the hasher: reported, since the parameter defaults to RandomState.
        self.map.contains_key(k) //~ site
    }
}

impl<K: Hash + Eq, V, S: BuildHasher> NoDefault<K, V, S> {
    pub fn has(&self, k: &K) -> bool {
        self.map.contains_key(k)
    }
}

// Enum variant payloads, tuple fields, tuple patterns.
pub enum En {
    A { m: HashMap<u8, u8> }, //~ map
    B(HashMap<u8, u8>), //~ map
    C,
}

pub struct Wrapped(HashSet<u8>); //~ map

pub struct Tup {
    t: (HashMap<u8, u8>, u32), //~ map
    w: Wrapped,
}

pub fn variants(e: &En, s: &Tup) -> bool {
    let a = match e {
        En::A { m } => m.get(&1).is_some(), //~ site
        En::B(m) => m.contains_key(&1), //~ site
        En::C => false,
    };
    a && s.t.0.get(&1).is_some() && s.w.0.contains(&1) //~ site site
}

pub fn tuple_pattern(p: (HashMap<u8, u8>, u8)) -> bool { //~ map
    let (m, _n) = p;
    m.contains_key(&1) //~ site
}

// A default-hasher set nested in a map of another kind. The outer `get` is a BTreeMap access and
// is not reported, although the field's name is also the nested set's name.
pub struct Nest {
    bt: BTreeMap<u8, HashSet<u32>>, //~ map
}

impl Nest {
    pub fn f(&self) -> bool {
        self.bt.get(&1).unwrap().contains(&1) //~ site
    }
}

// A local initialised after its declaration, and a qualified-path constructor.
pub fn late() -> bool {
    let mut m;
    m = HashMap::new(); //~ map
    m.insert(1u8, 1u8); //~ site
    let q = <HashMap<u8, u8>>::new(); //~ map
    q.contains_key(&1) //~ site
}
