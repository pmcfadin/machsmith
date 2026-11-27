# round3/probe

Counters for a probe branch (spec section 8). A probe answers a question about what the code does
on a workload, for example "how many lookups does one case make, and how many of them miss". A
probe is never a result and its timings are never quoted.

Files:

- `probe_counters.rs`: the snippet. No dependency beyond `std`; Linux only; editions 2021 and 2024.
- `fixture/`, `test_probe.sh`: the test. `bash round3/probe/test_probe.sh` (needs `rustc` 1.97.1 and `jq`).

## Use

1. On a probe branch of the codebase (never on a branch that will be measured), copy
   `probe_counters.rs` to the crate's `src/probe_counters.rs` and add `mod probe_counters;` to its
   `lib.rs`.
2. List the counters in the `probe_counters! { ... }` call at the bottom of the file. A name is a
   Rust identifier; it becomes the JSON key.
3. Count where the question is: `crate::probe_counters::NAME.add(1);`.
4. Build the bench with `round3/build.sh <codebase> <probe-branch> <bench>` and run
   `r3 run --kind probe --codebase C --workload W --base <bin> --cand <probe bin> [--targets f.json]`.

The bench source is not touched: nothing has to be called from `main`.

## What is written, and when

At process exit the snippet writes one JSON object, `{"NAME": n, ...}`, with every listed counter
(zeros included), to the file named by `R3_PROBE_OUT`. The referee sets that variable for each
bench process (`<scratch>/s<attempt>/<role>.probe.json`) and stores each arm's parsed file per
valid session in the record's `probe_counters`; an arm that wrote no file is stored as null. When
`R3_PROBE_OUT` is unset or empty, nothing is written and nothing is printed, so a probe binary run
by hand leaves no file behind. The file is written under a temporary name and renamed.

How the dump is triggered: a Criterion bench leaves through `main` returning (`criterion_main!`
writes `main`), and Rust does not drop statics, so a guard object in a static would never run. The
snippet instead places a function pointer in the ELF `.init_array` section; the loader calls it
before `main`, and it registers the dump with libc's `atexit`. `atexit` handlers run when `main`
returns and on `std::process::exit`. They do not run on `abort`, on a fatal signal, on `_exit`, or
when a panic aborts the process: then there is no file and the record has null for that arm. The
`.init_array` entry is in the same module as the counters, so it is linked into any binary that
uses a counter.

## Cost

`add` is `#[inline(always)]` and is one relaxed `fetch_add` on a static `AtomicU64`: on x86-64 a
single `lock add`/`lock inc` instruction, with no branch, no call and no "is it registered" check.
That is not free (a locked add is roughly 20 cycles uncontended), which is one more reason a probe
binary's timings are not results. Each counter is aligned to its own cache line, so counters bumped
from different threads do not share one. The dump runs once, after the last benchmark.

## Reading the numbers

- One bench process runs every selected case, with Criterion's warm-up and measurement loops, so a
  counter is a total over all iterations of all selected cases, and the iteration count differs from
  run to run. Use ratios of two counters (misses per lookup, resizes per insert), or count the
  iterations too (a counter bumped once per benchmark iteration) and divide.
- The referee runs the whole bench binary in every session, whatever `--targets` names (targets
  choose which cases are compared, not which run), so the counters of a `probe` record cover every
  case of the workload. To get counts for one case, run it by hand:
  `R3_PROBE_OUT=/tmp/x.json <bin> --bench --profile-time 1 '^<case id, regex-escaped>$'`.
  Set-up code of the other cases still runs in that process and is counted if it reaches a counter.
- Values are `u64`. A reader that parses JSON numbers as doubles loses exactness above 2^53.
- The file is small: about 30 bytes per counter plus the name.

## Not covered

- Per-case breakdown inside one process: Criterion has no hook the snippet could use without
  editing the bench.
- Platforms other than Linux/ELF.
- The test does not run the snippet under Criterion or through `r3 run --kind probe`; the referee's
  own tests cover the collection side with a stand-in bench.
