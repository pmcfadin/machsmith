// Maps with a non-default hasher or of another kind: nothing in this file may be reported.
// This crate does not build (its dependencies are not declared); the detector only parses it.
use ahash::AHashMap;
use dashmap::DashMap;
use hashbrown::HashMap;
use indexmap::IndexMap;
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use std::collections::BTreeMap;

pub struct Others {
    fx: FxHashMap<u32, u32>,
    fxs: FxHashSet<u32>,
    ah: AHashMap<u32, u32>,
    hb: HashMap<u32, u32>,
    ix: IndexMap<u32, u32>,
    dm: DashMap<u32, u32>,
    bt: BTreeMap<u32, u32>,
    third: std::collections::HashMap<u32, u32, FxBuildHasher>,
}

impl Others {
    pub fn touch(&mut self) -> bool {
        self.fx.insert(1, 1);
        self.fxs.insert(1);
        self.ah.insert(1, 1);
        self.hb.insert(1, 1);
        self.ix.insert(1, 1);
        self.dm.insert(1, 1);
        self.bt.insert(1, 1);
        self.third.insert(1, 1);
        let mut local = FxHashMap::default();
        local.insert(1u8, 1u8);
        let mut with = std::collections::HashMap::with_hasher(FxBuildHasher);
        with.insert(1u8, 1u8);
        self.fx.contains_key(&1) && self.fxs.contains(&1) && self.hb.get(&1).is_some()
    }
}
