// Round 4, test 1: a bump-allocator counterfactual. Never upstream; experiment branches only.
//
// Every allocation is a pointer bump in one pre-faulted arena; `dealloc` does nothing. It bounds
// from below what any allocator could cost on this workload (no free lists, no locking, no
// page faults inside the timed region), so `ratio(bump) - 1` is about the most an allocator
// change could ever buy. It also has a cost malloc does not: memory is never reused, so the
// working set streams through fresh cache lines. Read the result as a bound, not a design.
//
// Bounded: the arena is R4_BUMP_GIB GiB (default 24), mapped and pre-faulted at the first
// allocation. Past the end every request falls back to the system allocator and is counted;
// the counts are printed to stderr at exit (`r4-bump:` line), so a run that overflowed shows it.
// Zero-size and over-aligned (> 4096) requests also go to the system allocator.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

pub struct Bump;

static BASE: AtomicUsize = AtomicUsize::new(0);
static END: AtomicUsize = AtomicUsize::new(0);
static NEXT: AtomicUsize = AtomicUsize::new(0);
static INIT: AtomicUsize = AtomicUsize::new(0); // 0 none, 1 in progress, 2 ready, 3 failed
static SERVED: AtomicUsize = AtomicUsize::new(0);
static FALLBACK: AtomicUsize = AtomicUsize::new(0);
static FALLBACK_BYTES: AtomicUsize = AtomicUsize::new(0);

extern "C" {
    fn mmap(addr: *mut u8, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut u8;
    fn getenv(name: *const u8) -> *const u8;
    fn write(fd: i32, buf: *const u8, n: usize) -> isize;
}
const PROT_RW: i32 = 0x1 | 0x2;
const MAP_PRIVATE_ANON_NORESERVE_POPULATE: i32 = 0x02 | 0x20 | 0x4000 | 0x8000;

fn arena_bytes() -> usize {
    let mut gib: usize = 24;
    unsafe {
        let p = getenv(b"R4_BUMP_GIB\0".as_ptr());
        if !p.is_null() {
            let mut v = 0usize;
            let mut i = 0;
            while *p.add(i) >= b'0' && *p.add(i) <= b'9' {
                v = v * 10 + (*p.add(i) - b'0') as usize;
                i += 1;
            }
            if v > 0 {
                gib = v;
            }
        }
    }
    gib << 30
}

#[cold]
fn init() {
    if INIT.compare_exchange(0, 1, Relaxed, Relaxed).is_ok() {
        let len = arena_bytes();
        let p = unsafe { mmap(std::ptr::null_mut(), len, PROT_RW, MAP_PRIVATE_ANON_NORESERVE_POPULATE, -1, 0) };
        if p as isize == -1 || p.is_null() {
            INIT.store(3, Relaxed);
            return;
        }
        BASE.store(p as usize, Relaxed);
        NEXT.store(p as usize, Relaxed);
        END.store(p as usize + len, Relaxed);
        INIT.store(2, std::sync::atomic::Ordering::Release);
    } else {
        while INIT.load(std::sync::atomic::Ordering::Acquire) == 1 {
            std::hint::spin_loop();
        }
    }
}

unsafe impl GlobalAlloc for Bump {
    #[inline]
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        if INIT.load(Relaxed) != 2 {
            init();
        }
        let (size, align) = (l.size(), l.align());
        if INIT.load(Relaxed) == 2 && size != 0 && align <= 4096 {
            let mut cur = NEXT.load(Relaxed);
            loop {
                let start = (cur + align - 1) & !(align - 1);
                let new = start + size;
                if new > END.load(Relaxed) {
                    break;
                }
                match NEXT.compare_exchange_weak(cur, new, Relaxed, Relaxed) {
                    Ok(_) => {
                        SERVED.fetch_add(1, Relaxed);
                        return start as *mut u8;
                    }
                    Err(now) => cur = now,
                }
            }
        }
        FALLBACK.fetch_add(1, Relaxed);
        FALLBACK_BYTES.fetch_add(size, Relaxed);
        System.alloc(l)
    }

    #[inline]
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        let a = p as usize;
        if a >= BASE.load(Relaxed) && a < END.load(Relaxed) {
            return;
        }
        System.dealloc(p, l)
    }

    #[inline]
    unsafe fn realloc(&self, p: *mut u8, l: Layout, new_size: usize) -> *mut u8 {
        let a = p as usize;
        if a >= BASE.load(Relaxed) && a < END.load(Relaxed) {
            // grow in place when this block is the last one handed out
            let old_end = a + l.size();
            if new_size >= l.size() && NEXT.compare_exchange(old_end, a + new_size, Relaxed, Relaxed).is_ok() {
                if a + new_size <= END.load(Relaxed) {
                    return p;
                }
                NEXT.store(old_end, Relaxed);
            } else if new_size <= l.size() {
                return p;
            }
            let n = self.alloc(Layout::from_size_align_unchecked(new_size, l.align()));
            if !n.is_null() {
                std::ptr::copy_nonoverlapping(p, n, l.size().min(new_size));
            }
            return n;
        }
        System.realloc(p, l, new_size)
    }
}

fn put(buf: &mut [u8; 160], at: &mut usize, s: &[u8]) {
    for &b in s {
        if *at < buf.len() {
            buf[*at] = b;
            *at += 1;
        }
    }
}

fn put_num(buf: &mut [u8; 160], at: &mut usize, mut v: usize) {
    let mut d = [0u8; 20];
    let mut n = 0;
    loop {
        d[n] = b'0' + (v % 10) as u8;
        n += 1;
        v /= 10;
        if v == 0 {
            break;
        }
    }
    while n > 0 {
        n -= 1;
        put(buf, at, &d[n..n + 1]);
    }
}

extern "C" fn report() {
    let mut b = [0u8; 160];
    let mut at = 0;
    put(&mut b, &mut at, b"r4-bump: served=");
    put_num(&mut b, &mut at, SERVED.load(Relaxed));
    put(&mut b, &mut at, b" used_bytes=");
    put_num(&mut b, &mut at, NEXT.load(Relaxed).saturating_sub(BASE.load(Relaxed)));
    put(&mut b, &mut at, b" fallback=");
    put_num(&mut b, &mut at, FALLBACK.load(Relaxed));
    put(&mut b, &mut at, b" fallback_bytes=");
    put_num(&mut b, &mut at, FALLBACK_BYTES.load(Relaxed));
    put(&mut b, &mut at, b"\n");
    unsafe {
        write(2, b.as_ptr(), at);
    }
}

#[used]
#[link_section = ".fini_array"]
static R4_BUMP_REPORT: extern "C" fn() = report;
