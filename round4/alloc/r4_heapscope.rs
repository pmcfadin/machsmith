// Round 4, test 3A: heapscope, a sampling allocation tracer. Never upstream; trace builds only.
//
// Wraps the system allocator. Every allocation is counted (count and bytes, exact). One in
// R4_HS_EVERY allocations (default 64, a deterministic counter, not random) is sampled: its
// call stack (raw return addresses from the unwinder) is kept until it is freed, when the free's
// stack is taken too and both are written to the dump with the size. Allocations still live at
// exit are written with an empty free stack. `round4/heapscope.py` symbolizes the addresses and
// reports, per allocation site, the bytes and counts and the lowest common ancestor (LCA) of the
// alloc and free stacks: the frame that owns the allocation's whole lifetime, i.e. where a
// reused buffer or a hoisted allocation would go.
//
// Output: R4_HS_OUT (default ./heapscope.bin), written at exit. Format (little endian u64s):
//   header  b"R4HS0002", every, total_allocs, total_bytes, n_records, overflow, anchor, reallocs
//   record  size, n_alloc_frames, n_free_frames, alloc frames..., free frames...
// `anchor` is the runtime address of `r4_hs_anchor`, so the reader can undo ASLR.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

pub struct HeapScope;

const MAX_FRAMES: usize = 48;
const TABLE: usize = 1 << 20; // live sampled allocations (open addressing)
const OUT_BYTES: usize = 6 << 30; // record buffer, mapped lazily

#[repr(C)]
struct Live {
    ptr: usize, // 0 empty, 1 tombstone
    size: usize,
    n: usize,
    frames: [usize; MAX_FRAMES],
}

static TOTAL_ALLOCS: AtomicUsize = AtomicUsize::new(0);
static TOTAL_BYTES: AtomicUsize = AtomicUsize::new(0);
static TOTAL_REALLOCS: AtomicUsize = AtomicUsize::new(0);
static COUNTER: AtomicUsize = AtomicUsize::new(0);
static LOCK: AtomicBool = AtomicBool::new(false);
static mut LIVE: *mut Live = std::ptr::null_mut();
static mut OUT: *mut u64 = std::ptr::null_mut();
static mut OUT_LEN: usize = 0; // in u64s
static mut N_REC: usize = 0;
static mut OVERFLOW: usize = 0;
static mut EVERY: usize = 0;

thread_local! {
    static IN_HOOK: Cell<bool> = const { Cell::new(false) };
}

#[repr(C)]
struct UnwindCtx {
    _p: [u8; 0],
}
extern "C" {
    fn _Unwind_Backtrace(cb: extern "C" fn(*mut UnwindCtx, *mut std::ffi::c_void) -> i32, arg: *mut std::ffi::c_void) -> i32;
    fn _Unwind_GetIP(ctx: *mut UnwindCtx) -> usize;
    fn mmap(addr: *mut u8, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut u8;
    fn getenv(name: *const u8) -> *const u8;
    fn open(path: *const u8, flags: i32, mode: u32) -> i32;
    fn write(fd: i32, buf: *const u8, n: usize) -> isize;
    fn close(fd: i32) -> i32;
}

struct Frames {
    n: usize,
    skip: usize,
    f: [usize; MAX_FRAMES],
}

extern "C" fn cb(ctx: *mut UnwindCtx, arg: *mut std::ffi::c_void) -> i32 {
    let fr = unsafe { &mut *(arg as *mut Frames) };
    if fr.skip > 0 {
        fr.skip -= 1;
        return 0;
    }
    if fr.n >= MAX_FRAMES {
        return 4; // _URC_NORMAL_STOP
    }
    fr.f[fr.n] = unsafe { _Unwind_GetIP(ctx) };
    fr.n += 1;
    0
}

#[inline(never)]
fn stack() -> Frames {
    let mut fr = Frames { n: 0, skip: 2, f: [0; MAX_FRAMES] };
    unsafe { _Unwind_Backtrace(cb, &mut fr as *mut Frames as *mut std::ffi::c_void) };
    fr
}

#[inline(never)]
pub extern "C" fn r4_hs_anchor() {}

fn env_usize(name: &[u8], dflt: usize) -> usize {
    unsafe {
        let p = getenv(name.as_ptr());
        if p.is_null() {
            return dflt;
        }
        let (mut v, mut i) = (0usize, 0);
        while *p.add(i) >= b'0' && *p.add(i) <= b'9' {
            v = v * 10 + (*p.add(i) - b'0') as usize;
            i += 1;
        }
        if v == 0 {
            dflt
        } else {
            v
        }
    }
}

fn lock() {
    while LOCK.compare_exchange_weak(false, true, Relaxed, Relaxed).is_err() {
        std::hint::spin_loop();
    }
    std::sync::atomic::fence(std::sync::atomic::Ordering::Acquire);
}
fn unlock() {
    LOCK.store(false, std::sync::atomic::Ordering::Release);
}

unsafe fn ensure_init() -> bool {
    if LIVE.is_null() {
        EVERY = env_usize(b"R4_HS_EVERY\0", 64);
        let l = mmap(std::ptr::null_mut(), TABLE * std::mem::size_of::<Live>(), 3, 0x02 | 0x20 | 0x4000, -1, 0);
        let o = mmap(std::ptr::null_mut(), OUT_BYTES, 3, 0x02 | 0x20 | 0x4000, -1, 0);
        if l as isize == -1 || o as isize == -1 {
            return false;
        }
        LIVE = l as *mut Live;
        OUT = o as *mut u64;
    }
    true
}

unsafe fn emit(size: usize, a: &[usize], f: &[usize]) {
    let need = 3 + a.len() + f.len();
    if (OUT_LEN + need) * 8 > OUT_BYTES {
        OVERFLOW += 1;
        return;
    }
    let o = OUT.add(OUT_LEN);
    *o = size as u64;
    *o.add(1) = a.len() as u64;
    *o.add(2) = f.len() as u64;
    for (i, &x) in a.iter().enumerate() {
        *o.add(3 + i) = x as u64;
    }
    for (i, &x) in f.iter().enumerate() {
        *o.add(3 + a.len() + i) = x as u64;
    }
    OUT_LEN += need;
    N_REC += 1;
}

fn slot(p: usize) -> usize {
    (p >> 4).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 44 & (TABLE - 1)
}

unsafe fn sample_alloc(p: *mut u8, size: usize) {
    let fr = stack();
    lock();
    if ensure_init() {
        let mut i = slot(p as usize);
        for _ in 0..TABLE {
            let e = &mut *LIVE.add(i);
            if e.ptr <= 1 {
                e.ptr = p as usize;
                e.size = size;
                e.n = fr.n;
                e.frames = fr.f;
                break;
            }
            i = (i + 1) & (TABLE - 1);
        }
    }
    unlock();
}

unsafe fn sample_free(p: *mut u8) {
    if LIVE.is_null() {
        return;
    }
    // look up first without a stack walk: most frees are not of a sampled allocation
    lock();
    let mut i = slot(p as usize);
    let mut found = usize::MAX;
    for _ in 0..TABLE {
        let e = &*LIVE.add(i);
        if e.ptr == 0 {
            break;
        }
        if e.ptr == p as usize {
            found = i;
            break;
        }
        i = (i + 1) & (TABLE - 1);
    }
    if found == usize::MAX {
        unlock();
        return;
    }
    let (size, n, frames) = {
        let e = &mut *LIVE.add(found);
        let r = (e.size, e.n, e.frames);
        e.ptr = 1;
        r
    };
    unlock();
    let fr = stack();
    lock();
    emit(size, &frames[..n], &fr.f[..fr.n]);
    unlock();
}

unsafe fn sample_move(old: *mut u8, new: *mut u8, size: usize) {
    if LIVE.is_null() {
        return;
    }
    lock();
    let mut i = slot(old as usize);
    let mut found = usize::MAX;
    for _ in 0..TABLE {
        let e = &*LIVE.add(i);
        if e.ptr == 0 {
            break;
        }
        if e.ptr == old as usize {
            found = i;
            break;
        }
        i = (i + 1) & (TABLE - 1);
    }
    if found != usize::MAX {
        let (n, frames) = {
            let e = &mut *LIVE.add(found);
            e.ptr = 1;
            (e.n, e.frames)
        };
        let mut j = slot(new as usize);
        for _ in 0..TABLE {
            let e = &mut *LIVE.add(j);
            if e.ptr <= 1 {
                e.ptr = new as usize;
                e.size = size;
                e.n = n;
                e.frames = frames;
                break;
            }
            j = (j + 1) & (TABLE - 1);
        }
    }
    unlock();
}

#[inline]
fn hooked<R>(f: impl FnOnce() -> R, plain: impl FnOnce() -> R) -> R {
    IN_HOOK.with(|h| {
        if h.get() {
            plain()
        } else {
            h.set(true);
            let r = f();
            h.set(false);
            r
        }
    })
}

unsafe impl GlobalAlloc for HeapScope {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = System.alloc(l);
        TOTAL_ALLOCS.fetch_add(1, Relaxed);
        TOTAL_BYTES.fetch_add(l.size(), Relaxed);
        let every = if EVERY == 0 { 64 } else { EVERY };
        if !p.is_null() && COUNTER.fetch_add(1, Relaxed) % every == 0 {
            hooked(|| sample_alloc(p, l.size()), || ());
        }
        p
    }

    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        hooked(|| sample_free(p), || ());
        System.dealloc(p, l)
    }

    unsafe fn realloc(&self, p: *mut u8, l: Layout, new_size: usize) -> *mut u8 {
        // A realloc continues the same allocation's life: a sampled block keeps its alloc stack
        // and moves to the new address. Reallocs are counted on their own, not as allocations.
        let n = System.realloc(p, l, new_size);
        TOTAL_REALLOCS.fetch_add(1, Relaxed);
        if !n.is_null() {
            hooked(|| sample_move(p, n, new_size), || ());
        }
        n
    }
}

extern "C" fn dump() {
    IN_HOOK.with(|h| h.set(true));
    unsafe {
        lock();
        if !LIVE.is_null() {
            for i in 0..TABLE {
                let e = &*LIVE.add(i);
                if e.ptr > 1 {
                    let (s, n, fr) = (e.size, e.n, e.frames);
                    emit(s, &fr[..n], &[]);
                }
            }
        }
        let path = getenv(b"R4_HS_OUT\0".as_ptr());
        let path = if path.is_null() { b"heapscope.bin\0".as_ptr() } else { path };
        let fd = open(path, 0o1 | 0o100 | 0o1000, 0o644);
        if fd >= 0 {
            let every = if EVERY == 0 { 64 } else { EVERY };
            let hdr: [u64; 8] = [
                u64::from_le_bytes(*b"R4HS0002"),
                every as u64,
                TOTAL_ALLOCS.load(Relaxed) as u64,
                TOTAL_BYTES.load(Relaxed) as u64,
                N_REC as u64,
                OVERFLOW as u64,
                r4_hs_anchor as extern "C" fn() as usize as u64,
                TOTAL_REALLOCS.load(Relaxed) as u64,
            ];
            write(fd, hdr.as_ptr() as *const u8, 64);
            if !OUT.is_null() {
                let mut off = 0usize;
                let total = OUT_LEN * 8;
                while off < total {
                    let w = write(fd, (OUT as *const u8).add(off), (total - off).min(1 << 30));
                    if w <= 0 {
                        break;
                    }
                    off += w as usize;
                }
            }
            close(fd);
        }
        unlock();
    }
}

#[used]
#[link_section = ".fini_array"]
static R4_HS_DUMP: extern "C" fn() = dump;
