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

// A value computed by a closure that runs inside a map call. Its instructions are not hashing.
#[inline(always)]
fn heavy(k: u64) -> u64 {
    let mut x = k;
    for i in 0..64u64 {
        x = x.rotate_left(5) ^ x.wrapping_mul(0x9E37_79B9).wrapping_add(i);
    }
    x
}

#[inline(never)]
pub fn cached_one(c: &mut HashMap<u64, u64>, k: u64) -> u64 {
    *c.entry(k).or_insert_with(|| heavy(k)) // CACHED-ONE
}

#[inline(never)]
pub fn cached_two(c: &mut HashMap<u64, u64>, k: u64) -> u64 {
    *c.entry(k ^ 1) // CACHED-TWO
        .or_insert_with(|| heavy(k))
}

// The closure's body is standard-library helpers only. They are called by the closure, not by the
// map: their instructions are not hashing.
#[inline(never)]
pub fn cached_std(c: &mut HashMap<u64, u64>, k: u64) -> u64 {
    *c.entry(k).or_insert_with(|| { // CACHED-STD
        let mut x = k;
        for i in 0..64u32 {
            x = x.rotate_left(i % 63).wrapping_mul(0x9E37_79B9).swap_bytes() ^ u64::from(x.count_ones());
        }
        x
    })
}

// A lookup made by a closure that runs under `HashMap: FromIterator`.
#[inline(never)]
pub fn rebuild_one(ix: &HashMap<u64, u64>, keys: &[u64]) -> HashMap<u64, u64> {
    keys.iter().map(|k| (*k, *ix.get(k).unwrap_or(&0))).collect::<HashMap<_, _>>() // REBUILD-ONE
}

#[inline(never)]
pub fn rebuild_two(ix: &HashMap<u64, u64>, keys: &[u64]) -> HashMap<u64, u64> {
    keys.iter()
        .map(|k| (*k ^ 1, *ix.get(k).unwrap_or(&0))) // REBUILD-TWO
        .collect::<HashMap<_, _>>()
}

// A lookup made by a closure that runs under a map's own iterator.
#[inline(never)]
pub fn count_one(m: &HashMap<u64, u64>, set: &HashSet<u64>) -> usize {
    m.values().filter(|v| set.contains(v)).count() // COUNT-ONE
}

#[inline(never)]
pub fn count_two(m: &HashMap<u64, u64>, set: &HashSet<u64>) -> usize {
    m.values()
        .filter(|v| set.contains(&(**v ^ 1))) // COUNT-TWO
        .count()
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
    let mut cache: HashMap<u64, u64> = HashMap::new();
    let keys: Vec<u64> = (0..64).collect();
    for k in &keys {
        hits += cached_one(black_box(&mut cache), *k) as usize & 1;
        hits += cached_two(black_box(&mut cache), *k) as usize & 1;
        hits += cached_std(black_box(&mut cache), *k) as usize & 1;
    }
    hits += rebuild_one(black_box(&cache), black_box(&keys)).len();
    hits += rebuild_two(black_box(&cache), black_box(&keys)).len();
    hits += count_one(black_box(&cache), black_box(&ix.seen));
    hits += count_two(black_box(&cache), black_box(&ix.seen));
    println!("{hits}");
}
