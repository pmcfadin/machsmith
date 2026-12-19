// Shared stress body: vectors, strings, maps, reallocs, cross-thread frees. Returns a checksum
// so a broken allocator (overlapping blocks) shows up as a wrong sum, not only as a crash.
use std::collections::HashMap;

#[inline(never)]
pub fn work(seed: u64, n: usize) -> u64 {
    let mut sum = 0u64;
    let mut keep: Vec<Vec<u64>> = Vec::new();
    let mut m: HashMap<u64, String> = HashMap::new();
    for i in 0..n as u64 {
        let k = seed.wrapping_mul(31).wrapping_add(i);
        let mut v: Vec<u64> = Vec::new();
        for j in 0..(k % 37) {
            v.push(k ^ j); // grows by realloc
        }
        sum = sum.wrapping_add(v.iter().sum::<u64>());
        if i % 3 == 0 {
            keep.push(v);
        }
        m.insert(k % 500, format!("{k}-{i}"));
        if keep.len() > 200 {
            keep.drain(..100);
        }
    }
    for v in &keep {
        sum = sum.wrapping_add(v.iter().sum::<u64>());
    }
    for s in m.values() {
        sum = sum.wrapping_add(s.len() as u64);
    }
    sum
}

pub fn run() -> u64 {
    let hs: Vec<_> = (0..8u64).map(|t| std::thread::spawn(move || work(t, 20_000))).collect();
    let mut total = work(99, 20_000);
    for h in hs {
        total = total.wrapping_add(h.join().unwrap());
    }
    // a value allocated here and freed on another thread
    let b: Box<[u8]> = vec![7u8; 1 << 20].into_boxed_slice();
    let s = std::thread::spawn(move || b.iter().map(|&x| x as u64).sum::<u64>()).join().unwrap();
    total.wrapping_add(s)
}

/// Producer threads allocate, a consumer frees: the cross-thread pattern of CQLite's scan. Checks
/// the values survive and returns their sum; the slab's memory must stay bounded meanwhile.
pub fn cross_thread(rounds: usize) -> u64 {
    let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<String>>(64);
    let producers: Vec<_> = (0..4u64)
        .map(|t| {
            let tx = tx.clone();
            std::thread::spawn(move || {
                for i in 0..rounds as u64 {
                    let row: Vec<String> = (0..12).map(|c| format!("{t}:{i}:{c}")).collect();
                    tx.send(row).unwrap();
                }
            })
        })
        .collect();
    drop(tx);
    let mut sum = 0u64;
    for row in rx {
        sum = sum.wrapping_add(row.iter().map(|s| s.len() as u64).sum::<u64>());
    }
    for p in producers {
        p.join().unwrap();
    }
    sum
}
