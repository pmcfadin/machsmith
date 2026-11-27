//! Test fixture: a library that carries probe_counters.rs the way a probe branch would.
#[path = "../probe_counters.rs"]
mod probe_counters;

/// Counts `n` on EXAMPLE_A from each of `threads` threads. EXAMPLE_B stays 0.
pub fn work(threads: u64, n: u64) -> u64 {
    let hs: Vec<_> = (0..threads)
        .map(|_| {
            std::thread::spawn(move || {
                let mut x = 0u64;
                for i in 0..n {
                    x = x.wrapping_add(std::hint::black_box(i));
                    probe_counters::EXAMPLE_A.add(1);
                }
                x
            })
        })
        .collect();
    hs.into_iter().map(|h| h.join().unwrap()).fold(0, u64::wrapping_add)
}
