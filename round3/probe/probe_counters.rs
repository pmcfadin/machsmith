//! Named counters for a probe branch (round 3 spec section 8, `r3 run --kind probe`).
//!
//! Paste this file into the crate under study as `src/probe_counters.rs`, add `mod probe_counters;`
//! to its `lib.rs`, list the counters in the `probe_counters!` call at the bottom, and count with
//! `crate::probe_counters::NAME.add(1)`. No dependency, no change to the bench source.
//!
//! At process exit the counters are written as one JSON object, `{"NAME": n, ...}` (every listed
//! counter, zeros included), to the file named by the environment variable `R3_PROBE_OUT`. When
//! the variable is unset or empty nothing is written. See `round3/probe/README.md`.
//!
//! Linux only: the dump is registered with libc's `atexit` from an `.init_array` entry, so it
//! needs no call from `main` (a Criterion bench's `main` comes from `criterion_main!`).
//! Builds on editions 2021 and 2024 (rustc 1.82 or later).
#![allow(dead_code)]

use std::sync::atomic::{AtomicU64, Ordering};

/// One counter. Aligned to a cache line so that two counters bumped from different threads do
/// not share one.
#[repr(align(64))]
pub struct Counter {
    name: &'static str,
    value: AtomicU64,
}

impl Counter {
    pub const fn new(name: &'static str) -> Self {
        Counter { name, value: AtomicU64::new(0) }
    }

    /// One relaxed atomic add (`lock add` on x86-64): no branch, no call, no registration check.
    #[inline(always)]
    pub fn add(&self, n: u64) {
        self.value.fetch_add(n, Ordering::Relaxed);
    }

    pub fn get(&self) -> u64 {
        self.value.load(Ordering::Relaxed)
    }
}

/// `probe_counters! { A, B }` defines `pub static A`, `pub static B` and `ALL`, the list the dump
/// walks. A name is a Rust identifier, so it needs no JSON escaping.
macro_rules! probe_counters {
    ($($name:ident),* $(,)?) => {
        $(pub static $name: Counter = Counter::new(stringify!($name));)*
        pub static ALL: &[&Counter] = &[$(&$name),*];
    };
}

/// The counters as one JSON object, in the order they are listed.
pub fn to_json() -> String {
    let mut s = String::from("{");
    for (i, c) in ALL.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push('"');
        s.push_str(c.name);
        s.push_str("\":");
        s.push_str(&c.get().to_string());
    }
    s.push_str("}\n");
    s
}

/// Writes the counters to `$R3_PROBE_OUT` (temporary file, then rename, so a reader never sees
/// half a file). Never panics: an error is reported on stderr and the exit status is unchanged.
extern "C" fn dump_at_exit() {
    let Some(path) = std::env::var_os("R3_PROBE_OUT") else { return };
    if path.is_empty() {
        return;
    }
    let mut tmp = path.clone();
    tmp.push(format!(".tmp.{}", std::process::id()));
    let res = std::fs::write(&tmp, to_json()).and_then(|()| std::fs::rename(&tmp, &path));
    if let Err(e) = res {
        let _ = std::fs::remove_file(&tmp);
        eprintln!("probe_counters: cannot write {}: {e}", path.to_string_lossy());
    }
}

unsafe extern "C" {
    fn atexit(cb: extern "C" fn()) -> i32;
}

extern "C" fn register() {
    // Runs before `main`. atexit handlers run when `main` returns and on `std::process::exit`;
    // not on abort, a fatal signal, or `_exit`.
    unsafe {
        atexit(dump_at_exit);
    }
}

// The loader calls every `.init_array` entry of the executable. This static lives in the same
// module, hence the same object file, as the counters, so it is linked in whenever a counter is.
#[used]
#[unsafe(link_section = ".init_array")]
static REGISTER: extern "C" fn() = register;

// Edit this list. Counter names are the JSON keys.
probe_counters! { EXAMPLE_A, EXAMPLE_B }
