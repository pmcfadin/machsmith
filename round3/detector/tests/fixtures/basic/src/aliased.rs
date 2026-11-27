use std::collections::HashMap as Dict;
use std::collections::{BTreeMap, HashSet as Bag};

pub fn count(words: &[String]) -> usize {
    let mut seen: Dict<String, usize> = Dict::new(); //~ map
    for w in words {
        seen.insert(w.clone(), 1); //~ site
    }
    let mut bag = Bag::new(); //~ map
    bag.insert(1u32); //~ site
    let mut tree: BTreeMap<u32, u32> = BTreeMap::new();
    tree.insert(1, 2);
    if tree.contains_key(&1) && bag.contains(&1) { //~ site
        return seen.len();
    }
    0
}
