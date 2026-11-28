// Fixture for the hot join. It is compiled by the tests (rustc -O -g) and never run or profiled:
// the tests write a synthetic profile from the addresses of its instructions.
use std::collections::{HashMap, HashSet};
use std::hint::black_box;

pub struct Index {
    pub by_key: HashMap<Vec<u8>, usize>,
    pub seen: HashSet<u64>,
}

#[inline(never)]
pub fn lookup(ix: &Index, key: &[u8]) -> Option<usize> {
    ix.by_key
        .get(key) // LOOKUP-SITE
        .copied()
}

#[inline(never)]
pub fn mark(ix: &mut Index, id: u64) -> bool {
    ix.seen.insert(id) // MARK-SITE
}

#[inline(never)]
pub fn no_map_here(v: &[u64], x: u64) -> bool {
    v.contains(&x)
}

fn main() {
    let mut ix = Index { by_key: HashMap::new(), seen: HashSet::new() };
    for i in 0..1000u64 {
        ix.by_key.insert(i.to_le_bytes().to_vec(), i as usize);
    }
    let mut hits = 0usize;
    for i in 0..2000u64 {
        if lookup(black_box(&ix), black_box(&i.to_le_bytes())).is_some() {
            hits += 1;
        }
        if mark(black_box(&mut ix), black_box(i % 7)) {
            hits += 1;
        }
    }
    let v: Vec<u64> = (0..64).collect();
    if no_map_here(black_box(&v), 63) {
        hits += 1;
    }
    println!("{hits}");
}
