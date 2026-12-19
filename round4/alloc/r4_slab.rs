// Round 4, test 1: the "near-free allocator" counterfactual. Never upstream; experiment branches only.
//
// Replaces the bump arm (D4-7): a bump allocator never reuses memory, and one ws0 pass needs about
// 21 GiB of it, more than this shared host can safely give. This allocator costs almost as little
// per call and is bounded by the live set:
//
// - power-of-two size classes from 16 B to 32 KiB, alignment up to 16;
// - per thread, one LIFO free list per class (a pop or a push: no lock, no atomics, no headers
//   on the common path);
// - a freed block goes on the freeing thread's list; a thread holding more than 2 x BATCH free
//   blocks of a class moves BATCH of them to a global per-class list (one spinlock per class), and
//   an empty thread list first takes up to BATCH blocks from there, so blocks freed on one thread
//   are reused by another and memory stays bounded by the live set plus the caches (CQLite's scan
//   allocates on its worker threads and frees on the consumer's); only then is a block carved from
//   a per-thread 2 MiB chunk taken from the system allocator. Memory is never returned to the system;
// - larger or more-aligned requests go to the system allocator, chosen by the layout alone, so
//   `alloc` and `dealloc` always agree on who owns a block.
//
// It skips everything a real allocator pays for (size headers, thread caches with return paths,
// fragmentation control, returning memory), so `ratio(slab) - 1` is about the most an allocator
// change could buy on a workload; a bound, not a design.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering::{Acquire, Relaxed, Release}};

pub struct Slab;

const CLASSES: usize = 12; // 16 << 0 ..= 16 << 11 = 32 KiB
const MAX_SMALL: usize = 16 << (CLASSES - 1);
const CHUNK: usize = 2 << 20;
const BATCH: usize = 64;

static GLOBAL: [AtomicPtr<u8>; CLASSES] = [const { AtomicPtr::new(std::ptr::null_mut()) }; CLASSES];
static GLOCK: [AtomicBool; CLASSES] = [const { AtomicBool::new(false) }; CLASSES];

fn glock(c: usize) {
    while GLOCK[c].compare_exchange_weak(false, true, Acquire, Relaxed).is_err() {
        std::hint::spin_loop();
    }
}
fn gunlock(c: usize) {
    GLOCK[c].store(false, Release);
}

#[inline]
unsafe fn next(p: *mut u8) -> *mut u8 {
    *(p as *mut *mut u8)
}
#[inline]
unsafe fn set_next(p: *mut u8, n: *mut u8) {
    *(p as *mut *mut u8) = n;
}

thread_local! {
    static FREE: [Cell<*mut u8>; CLASSES] = const { [const { Cell::new(std::ptr::null_mut()) }; CLASSES] };
    static CUR: Cell<usize> = const { Cell::new(0) };
    static END: Cell<usize> = const { Cell::new(0) };
    static COUNT: [Cell<usize>; CLASSES] = const { [const { Cell::new(0) }; CLASSES] };
}

#[inline]
fn class_of(l: &Layout) -> Option<usize> {
    let s = l.size().max(16);
    if s > MAX_SMALL || l.align() > 16 {
        return None;
    }
    Some((s.next_power_of_two().trailing_zeros() - 4) as usize)
}

#[cold]
unsafe fn refill(c: usize) -> *mut u8 {
    // first: a batch from the global list of this class
    glock(c);
    let head = GLOBAL[c].load(Relaxed);
    if !head.is_null() {
        let mut tail = head;
        let mut n = 1;
        while n < BATCH && !next(tail).is_null() {
            tail = next(tail);
            n += 1;
        }
        GLOBAL[c].store(next(tail), Relaxed);
        gunlock(c);
        // hand out `head`, keep the rest of the batch on this thread
        let rest = if tail == head { std::ptr::null_mut() } else { next(head) };
        set_next(tail, std::ptr::null_mut());
        FREE.with(|f| {
            if !rest.is_null() {
                set_next(tail, f[c].get());
                f[c].set(rest);
            }
        });
        COUNT.with(|k| k[c].set(k[c].get() + n - 1));
        return head;
    }
    gunlock(c);
    let size = 16usize << c;
    let (cur, end) = (CUR.with(|x| x.get()), END.with(|x| x.get()));
    let (mut p, mut e) = (cur, end);
    if p == 0 || p + size > e {
        let chunk = System.alloc(Layout::from_size_align_unchecked(CHUNK, 4096));
        if chunk.is_null() {
            return chunk;
        }
        p = chunk as usize;
        e = p + CHUNK;
    }
    CUR.with(|x| x.set(p + size));
    END.with(|x| x.set(e));
    p as *mut u8
}

#[cold]
unsafe fn spill(c: usize) {
    // move BATCH blocks from this thread's list to the global list of the class
    let (head, tail) = FREE.with(|f| {
        let head = f[c].get();
        let mut tail = head;
        for _ in 1..BATCH {
            tail = next(tail);
        }
        f[c].set(next(tail));
        (head, tail)
    });
    COUNT.with(|k| k[c].set(k[c].get() - BATCH));
    glock(c);
    set_next(tail, GLOBAL[c].load(Relaxed));
    GLOBAL[c].store(head, Relaxed);
    gunlock(c);
}

unsafe impl GlobalAlloc for Slab {
    #[inline]
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        match class_of(&l) {
            Some(c) => {
                let head = FREE.with(|f| {
                    let h = f[c].get();
                    if !h.is_null() {
                        f[c].set(next(h));
                        COUNT.with(|k| k[c].set(k[c].get() - 1));
                    }
                    h
                });
                if head.is_null() {
                    refill(c)
                } else {
                    head
                }
            }
            None => System.alloc(l),
        }
    }

    #[inline]
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        match class_of(&l) {
            Some(c) => {
                FREE.with(|f| {
                    set_next(p, f[c].get());
                    f[c].set(p);
                });
                let n = COUNT.with(|k| {
                    let n = k[c].get() + 1;
                    k[c].set(n);
                    n
                });
                if n > 2 * BATCH {
                    spill(c);
                }
            }
            None => System.dealloc(p, l),
        }
    }

    #[inline]
    unsafe fn realloc(&self, p: *mut u8, l: Layout, new_size: usize) -> *mut u8 {
        let nl = Layout::from_size_align_unchecked(new_size, l.align());
        match (class_of(&l), class_of(&nl)) {
            (Some(a), Some(b)) if a == b => p,
            (None, None) => System.realloc(p, l, new_size),
            _ => {
                let n = self.alloc(nl);
                if !n.is_null() {
                    std::ptr::copy_nonoverlapping(p, n, l.size().min(new_size));
                    self.dealloc(p, l);
                }
                n
            }
        }
    }
}
