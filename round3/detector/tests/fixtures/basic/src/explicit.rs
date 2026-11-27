use std::collections::hash_map::{DefaultHasher, RandomState};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::BuildHasherDefault;

type Fast<K, V> = HashMap<K, V, BuildHasherDefault<DefaultHasher>>;

pub struct Explicit {
    a: HashMap<u32, u32, BuildHasherDefault<DefaultHasher>>,
    b: Fast<String, u32>,
    c: HashSet<u32, BuildHasherDefault<DefaultHasher>>,
    d: BTreeMap<u32, u32>,
    // An explicitly spelled std RandomState is still the default SipHash hasher.
    e: HashMap<u32, u32, RandomState>, //~ map
}

impl Explicit {
    pub fn touch(&mut self) -> bool {
        self.a.insert(1, 1);
        self.b.insert(String::new(), 1);
        self.c.insert(1);
        self.d.insert(1, 1);
        self.e.insert(1, 1); //~ site
        let mut w = HashMap::with_hasher(BuildHasherDefault::<DefaultHasher>::default());
        w.insert(1u8, 1u8);
        let mut x: Fast<u8, u8> = HashMap::default();
        x.insert(1, 1);
        self.a.contains_key(&1) && self.c.contains(&1) && self.d.contains_key(&1)
    }
}
