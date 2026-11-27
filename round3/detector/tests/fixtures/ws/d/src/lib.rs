// Imports switched by `cfg`, and imports written inside function bodies.
// This crate does not build (its dependencies are not declared); the detector only parses it.

// One of the two imports is std's map. Which one is compiled depends on a feature the detector
// does not evaluate: the map is reported with `hasher: "cfg-ambiguous"`.
#[cfg(not(feature = "std"))]
use hashbrown::HashMap;
#[cfg(feature = "std")]
use std::collections::HashMap;

pub struct Amb {
    m: HashMap<u8, u8>, //~ map
}

impl Amb {
    pub fn f(&self) -> bool {
        self.m.contains_key(&1) //~ site
    }
}

pub mod rev {
    // The same, with the std import written first.
    #[cfg(feature = "std")]
    use std::collections::HashSet;
    #[cfg(not(feature = "std"))]
    use hashbrown::HashSet;

    pub fn f() -> bool {
        let mut s: HashSet<u8> = HashSet::new(); //~ map
        s.insert(1) //~ site
    }
}

pub mod scoped {
    // A `use` inside a function body is visible in that body only.
    pub fn a() {
        use rustc_hash::FxHashMap as Map;
        let mut m: Map<u8, u8> = Map::default();
        m.insert(1, 1);
    }

    pub fn b() {
        use std::collections::HashMap as Map;
        let mut m: Map<u8, u8> = Map::new(); //~ map
        m.insert(1, 1); //~ site
    }

    pub fn c() {
        use std::collections::HashMap;
        let _ = HashMap::<u8, u8>::new();
    }

    pub fn d() {
        use hashbrown::HashMap;
        let m: HashMap<u8, u8> = HashMap::new();
        m.get(&1);
    }
}
