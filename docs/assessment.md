# Machsmith Council Assessment: Research Post-Mortem & Out-of-the-Box Tool Strategy

**Date:** 19 December 2026  
**Scope:** Independent technical evaluation of `machsmith` Rounds 1–3 (`experiment/`, `round2/`, `round3/`), the rule catalogue (`docs/rules/`), the decision logs (`DECISIONS.md`), the Referee implementation (`round3/referee/src/`), the static+profile detector (`round3/detector/`), and the Round 4 design (`docs/specs/2026-12-19-round-4-design.md`).

---

## Executive Summary & Council Verdict

`machsmith` began on 12 November 2026 with a compiler-beating question: *"Can an LLM hand-tune x86-64 assembly better than rustc/LLVM?"* Three disciplined experimental rounds later, the project empirically falsified most of its initial hypotheses — hand-written assembly, static AST rule detectors, and linear gain predictors — and **accidentally discovered something far more valuable**:

> **In an era of cheap, infinitely plausible AI-generated "optimizations," the bottleneck is no longer generating patches. It is reliably separating real speedups from noise, binary-layout luck, policy regressions, and microbenchmark theater.**

### Unanimous Council Verdict: **BUILD A TOOL — BUT PIVOT ITS SHAPE BEFORE LOCKING IN ROUND 4**

**Short version — is this project a dead end? No, but its current direction almost is:**
* **Dead ends (already proven):** LLM-written assembly beating LLVM (Round 1), static AST rule detectors (Round 3: `0` hot sites found), linear gain predictors (`1/9` held), and chasing more single-site local micro-hotspots in CQLite (the easy local wins are taken).
* **Not a dead end (the real breakthrough):** The zero-LLM **Referee + adversarial verification loop** (`round3/referee/` + `check_citations.py` + separated Fixer/Reviewer/Referee roles), paired with compiler/allocation diagnostic lenses and pointed at real end-to-end workloads across any performance-critical Rust project.

1. **The true crown jewel of `machsmith` is the Referee and its adversarial verification protocol** (`round3/referee/` + `check_citations.py` + separated Fixer/Reviewer/Referee roles) — not the rule catalogue, not the AST detector, and not three CQLite microbenchmark PRs.
2. **Do not trap that breakthrough inside a CQLite-specific script on a noisy shared host.** All three confirmed wins so far moved synthetic or legacy microbenchmarks (`partition_lookup`, `decode`) while moving CQLite's actual `read` benchmark by **0%**. The easy local hot spots in CQLite are now gone; what remains (`H3` 31% diffuse allocator, `H4` 11% public-API `Arc<str>` clones, `H5` 5% multi-chunk copy) is architectural, not patchable by single-site local tweaks.
3. **Round 4's current design (`docs/specs/2026-12-19-round-4-design.md`) carries three high-severity technical flaws** that should be amended before building: (a) gating daytime screens on `instructions:u` (-5%) directly contradicts Round 1's own empirical warning and introduces an LLM reward-hacking bypass; (b) measuring `--profile bench` instead of `release` (FatLTO) with byte-identical A/A nulls leaves results vulnerable to inlining divergence and linker layout variance; and (c) allowing PRs when a microbenchmark wins and `ws0` merely fails to regress institutionalizes microbenchmark Goodharting.
4. **The highest-leverage tool to build** is a modular, language-agnostic **Performance Truth Oracle (`benchref` CLI + MCP Server + CI Verifier)** upgraded with layout-randomized nulls and sequential stopping, paired with **pluggable compiler/systems diagnostic & verification lenses** (LLVM optimization remarks & PGO value profiles, lifetime-scoped allocation attribution, and proof-carrying semantic/envelope checks) — using CQLite (`ws0`) as its *first configuration*, not its hardcoded boundary.

### Why This Combination Is Uniquely Valuable

Most existing tools solve only one slice of performance engineering and fail on the rest (`Criterion`/`hyperfine` lack anti-p-hacking ledgers and null calibration; AI coding agents grade their own homework; Valgrind simulators like CodSpeed miss real CPU/cache/branch microarchitecture; academic stats papers aren't wired into Git/PR workflows). `machsmith` fused **five ingredients** almost nobody else combines:

1. **Self-calibrating hardware honesty:** Measures the machine's own noise floor first (`A` vs `A` null band `b` → `T = max(0.05, 2b)`) and verifies sensitivity with planted slowdowns (`LOST`) and no-ops (`TIED`), yielding four honest verdicts (`WON`/`LOST`/`TIED`/`INCONCLUSIVE`).
2. **Treating AI agents as accidental p-hackers:** Compiles anti-p-hacking into the binary—interleaved randomized pinned sessions, stack-padding jitter, live noise gating that wipes partial numbers on failure, an append-only SHA-256 ledger, and automated PR citation auditing (`check_citations.py`).
3. **Strict separation of powers (`Fixer ≠ Reviewer ≠ Referee`):** The agent proposing a patch can neither certify its own speedup nor self-approve security/policy compliance.
4. **Real hardware execution instead of instruction simulation:** Captures real cache, allocator, branch, and inlining effects while absorbing hardware jitter statistically.
5. **Optimizing *above* LLVM's legal ceiling:** Uses LLMs for source-level data representation, staging, and memory-ownership changes that compilers are forbidden from making under the *as-if* rule, checked immediately against reality.

---

## The Expert Council

| Member | Specialty | Primary Audit Focus |
|---|---|---|
| **Dr. Elena Rostova** | Principal Compiler Engineer (LLVM, rustc HIR/MIR, PGO/BOLT, ABI/inlining) | Round 1 codegen/ABI mechanics, `bench` vs `release` LTO, `syn` vs MIR/LLVM-IR detection, compiler-native LLM dossiers |
| **Prof. Marcus Vance** | Systems & Empirical Performance Methodology (PMU, Coz, Stabilizer, statistics) | Line-by-line audit of `round3/referee/src/`, statistical power, layout variance, failure of `P-share`/`P-probe`, `instructions:u` screen |
| **Dr. Priya Subramanian** | Programming Languages, Program Synthesis & Formal Verification (Cozy, Kani, Miri) | Algebraic/representation nature of wins, DoS/security policy contradictions (`D3-33`), equivalence verification, adversarial envelopes |
| **Dr. Kenji Takahashi** | Principal Systems & Storage-Engine Architect (LSM/SSTables, Arrow, allocators, arenas) | Microbench vs end-to-end reality, CQLite vs `arrow-rs` profile contrast, cracking the 31% allocator wall (`H3`) and 71-file `H4` failure |
| **Dr. Sarah Lindqvist** | Developer Tools Architect & AI-Assisted SE Researcher (MCP, agent harnesses, CI) | Agentic governance & controller drift (`DECISIONS.md`), productization of the Referee, killing shared-host noise, staged OSS roadmap |

---

## Part I: What We Actually Learned (Post-Mortem of Rounds 1–3)

### 1.1 Compiler & Codegen Reality (Round 1)
Round 1 (`docs/results/2026-11-llm-asm-experiment.md`) produced a textbook demonstration of where LLVM succeeds, where its phase-ordering breaks, and why isolated assembly micro-tuning is a dead end:

* **Inlining crushes hand-written assembly across ABI walls.** On `vint`, `B.asm` beat `A.r3` at `0.867` (`9.72` vs `11.20` cycles/op, `L000016`), but LLVM's own inlined version `A.inline` ran at **`5.32` cycles/op** (a **2.103×** boundary tax) and cut branch misses by **4.5×–5×** (`0.0450` → `0.0087`). Calling across a C boundary forces a `*mut u64` store-reload round-trip on the critical path, kills cross-procedural `SROA`/`Mem2Reg` and loop LICM, and collapses call-site BTB/TAGE history.
* **The `vint` win was an LLVM `RegAllocGreedy` / `ShrinkWrap` phase-ordering bug — fixable in Rust.** In `experiment/candidates/vint/BRIEF/A.r3.s`, copying a dynamic `1..=8` byte slice into `[0u8; 8]` prevented constant-length `memcpy` lowering; PGO peeled widths 2, 1, and 6, leaving a `0.08%`-taken `memcpy@GLIBC` GOT call. Because that cold call clobbers all caller-saved registers, `RegAllocGreedy` assigned the first byte to callee-saved `%rbx` at entry, blocking `ShrinkWrap` from sinking `push %r15/%r14/%rbx; sub $0x10, %rsp` past the **81.11%**-taken 1-byte fast path. Moving the slow path into `#[cold] #[inline(never)]` turned it into a tail call (`jmp`), letting Rust (`B.rust`, `0.8899`, TIED with `B.asm` at `0.975`) capture virtually the entire assembly win.
* **Instruction count decouples sharply from cycles on latency-bound code.** On `index_framing` (`L000013`), `B.rust` retired **42.0% fewer instructions** than `A.r3` (`48.60` vs `83.75`) and fewer instructions and branch misses than `B.asm` (`52.45`), yet **TIED** `A.r3` (`0.9828`). Meanwhile `A.r3` vs `A.inline` had a *negative* boundary tax (`0.939` — inlining was 6.1% slower despite 20.6% fewer instructions), matching the size of `B.asm`'s narrow `0.943` win.
* **The kernels were irrelevant to end-to-end speed.** `decode_unsigned` was `0.09%` of `read` and `0.04%` of `decode`; `bti_sparse_find` recorded `0` calls; and `read`'s entire `own_decoding` bucket was only `5.8%` (`experiment/results/profile/read.json`).

### 1.2 None of the Wins Were Compiler Peepholes — And None Moved `read`
Every confirmed win across Rounds 2–3 was a **data-representation or staging transformation** outside LLVM's *as-if* rule, living behind a private module boundary — and **all three moved synthetic/legacy microbenchmarks while moving CQLite's actual `read` benchmark by 0%**:

| Win | Mechanism (PL Lens) | Target Bench Ratio | Actual `read` Cross-Check (T=0.05) | What Was Actually Optimized (Systems Lens) | Unmeasured Externalities |
|---|---|---|---|---|---|
| **H1** `default-siphash-on-hot-map` (PR #4660) | Shadow-index duplication + cryptographic hash weakening (`SipHash-1-3` → `FxHash`) | `partition_lookup`: **0.4419** (`R2-000031`) | **0.9895** TIED (`R2-000032`) | 10-entry, L1-resident map of 16B keys, 100% hits; lookup was 96–97% of bench. Production's Summary-guided path returns before calling `lookup_partition`. | Doubles index lookup memory (second private map beside public `key_lookup`), adds index-build time, loses hash-DoS resistance. |
| **Slot 1 / H2** `type-string-parse-per-decoded-value` (PR #4731) | Stateful dynamic partial evaluation (per-thread 256-entry memo, no eviction) | `decode` (30/31): **0.6151** (`R3-000033`) | **0.9935** TIED (`R3-000034`) | Hammers the same 28 type strings across ~1.28B calls (`h = 0.99999998`, `R3-000017`). Only production caller sits on the **legacy fallback block path**, not `read`'s hot path. | Per-thread retained memory; permanent cliff if >256 distinct type strings; kept SipHash on hot path to obey DoS policy (`D3-33`). |
| **Slot 4** `out-of-line-bcmp-on-short-key-map-hit` (PR #4732) | Sum-type small-key specialization (≤16B inline `(len, u64, u64)` split map) | `partition_lookup`: **0.6606** (`R3-000043`) | **1.0012** TIED (`R3-000044`) | Stacked onto the exact same 10-key, 217-byte `nb-1-big-Index.db` fixture. Confounded with hashing & inlining changes (`D3-37`). | Untested on >16B composite keys, misses, or L3-spilling maps; `lookup_partition` stopped inlining into bench closure (`D3-37`). |

**Concrete net benefits delivered to CQLite so far (beyond the raw ratios):**
1. **Three clean, verified performance PRs** (1 merged: **#4660**, `2.26×` faster `partition_lookup`; 2 open & gate-passing: **#4731**, `1.63×` faster `decode`, and **#4732**, `1.51×` faster `partition_lookup` stacked on #4660 for `~3.4×` combined)—all with zero public API changes, zero `unsafe`, and zero cross-workload regressions.
2. **Three costly bad changes prevented before merge:** (a) blocked a massive **71-file public-API breaking refactor (`H4`)** predicted at 10–13% that actually measured **TIED (`0.9826`, `R2-000052`)**; (b) blocked dead single-chunk complexity (`H5`, **TIED `1.0132`, `R2-000041`**); and (c) caught a **DoS security policy violation (`D3-33`)** where a faster non-keyed hash map was proposed for untrusted type strings in #4731.
3. **Clear architectural X-ray of `read`:** Proved that low-level byte/varint decoding is `<6%` of `read` (preventing wasted effort on manual SIMD/assembly decoders) and mapped the true bottlenecks (`~31%` allocator, `~11%` `Arc<str>` refcount churn, `~5%` multi-chunk `memcpy`)—while keeping expectations honest that end-to-end `read` throughput has not moved measurably yet.

### 1.3 Why Linear Gain Prediction Failed (1 of 9 Held) & Why `P-probe` Added Zero Value
Across Rounds 2 and 3, `P-share` ($1 - s \cdot f$) held only **1 of 9 times**, missing in **both directions**:
* **Optimistic misses:** Round 2 `H5` (`1.0132` vs `0.893–0.934`, `R2-000041`), Round 2 `H4` proposal (`0.9826` vs `0.87–0.90`, `R2-000052`), Round 3 Slot 1 (`0.6151` vs `0.35–0.59`, `R3-000033`).
* **Pessimistic misses:** Round 2 `H1` (`0.4419` vs `0.46–0.72`, `R2-000031`), Round 3 Slot 4 (`0.6606` vs `0.73–0.93`, `R3-000043` — exceeding `__bcmp_ifunc_target`'s own highest share in 2 of 6 cases!).

**Root cause:** $1 - s \cdot f$ assumes an additive, in-order 1985 CPU with zero replacement cost. On an 8-wide out-of-order Zen 5 core:
1. **Unmodeled replacement cost ($c_{\text{new}}$):** Removing a work bucket replaces it with new work (SipHash + TLS lookup in Slot 1; `RowValues` indirection across 71 files in `H4`).
2. **OoO pipeline hiding & non-PEBS skid:** Flat `cycles:u` (`round3/profile.sh:134`, without precise `:p`/`:pp` or IBS) measures where instructions retire and where stalls pile up — not what sits on the critical path. Deleting off-critical-path `Arc::clone` atomics (`H4`) or shifting a cache miss simply migrates the stall to the next consumer.
3. **Non-linear coupled codegen:** In Slot 4, unboxing short keys simultaneously eliminated 5 stack spills/reloads around `call *%r12` (`bcmp@GLIBC`), deleted an `Arc` pointer chase, and changed `FxHasher` from slice hashing to 3 fixed-width word writes — compounding gains beyond the target frame's share.
4. **`P-probe` added zero predictive power** because synthetic Criterion fixtures held `h = 1.0` by construction (`R3-000017`, `R3-000041`), while costing throwaway instrumented branches that ran 1.46×–5.51× slower.

### 1.4 The Architectural Wall: CQLite `read` vs. `arrow-rs` `arrow_reader`
Comparing CQLite's `read` profile (`round3/results/profile/cqlite/HOTSPOTS.md`) against `arrow-rs/parquet`'s `arrow_reader` (`round3/results/profile/arrow-rs/HOTSPOTS.md`) exposes why local hot-spot patching has hit a wall:

* **`arrow-rs` `arrow_reader` (columnar, batch-oriented):** Allocator is **<3%** (absent from the confirmed table). The CPU actually decodes bytes: `memcpy` (`14.12–14.47%`), `DeltaBitPackDecoder::get` (`4.80–5.24%`), `byte_stream_split_decoder` (`4.19–4.25%`), `BitReader::get_batch` (`3.67–4.04%`). *(By contrast, `arrow-rs` `metadata` — its object-at-a-time Thrift parser — relapses to `allocator` 8.20–8.34% and `Arc<ColumnDescriptor>::drop` 6.58–6.76%.)*
* **CQLite `read` (row-at-a-time, heap-allocating object graph):** **~30–31%** in the heap allocator (`H3`), **~10–11%** in `Arc<str>` refcount churn (`H4`), **~5%** in `memcpy` stitching 15–20 cached chunks (`H5`), and only **5.8%** in own decoding.

`H3`'s regrouping (`round3/results/profile/cqlite/H3-regroup.md`, `R3-000012..14`) confirms a **flat-profile allocator wall**: `Column` (`10.79–11.05%`, spiking to `39.33–39.92%` in `get_partition_big`), `String` (`9.25–9.39%` by CQLite type; `15.3%` by stdlib), `Box<future>` (`5.30–9.02%`), `Arc<str>`, `HashMap<Arc<str>, Value>`, `Vec<(Arc<str>, Value)>`, plus **56.80–60.96% untyped** (`29–33%` inconsistent LBR stacks). Meanwhile, `H4`'s 71-file, `+1,256/−292` LOC public-API rewrite **still TIED at `0.9826`** (`R2-000052`) because `QueryRow::values` kept building a per-row SipHash table with extra indirection. And `H5` **TIED at `1.0132`** (`R2-000041`) because real queries stitch 15–20 chunks, requiring a segmented zero-copy cursor rather than a single-chunk `Cow` wrapper.

### 1.5 Audit of the Referee & Agentic Governance
An audit of `round3/referee/src/` (`stats.rs`, `verdicts.rs`, `host.rs`, `session.rs`, `run.rs`, `ledger.rs`, `criterion.rs`) and `DECISIONS.md` revealed **world-class statistical instincts alongside five concrete engineering blind spots**:

**What is genuinely rare and best-in-class:**
* **Tamper-evident provenance:** Exclusive `flock` + `fsync` append-only JSONL ledger (`ledger.rs:179-213`), self-hashed `/proc/self/exe` (`ledger.rs:68-77`), build-manifest verification (`run.rs:229-270`), and hard stripping of partial ratios on `NOISE_GATE_FAILED` / `aborted` (`run.rs:671-676`).
* **Anti-bias execution:** Interleaved pinned-core sessions in `ChaCha8Rng`-randomized order (`session.rs:305-310`), Mytkowicz-style environment stack-padding jitter (`R3_PAD` up to `4095` bytes, `session.rs:20,311`), and pinning the referee itself off the measuring core and SMT sibling (`keep_off_core`, `run.rs:621-641`).
* **Calibrated four-way verdicts:** Empirical A/A null bands setting `T = max(0.05, 2b)` with `WON`/`LOST`/`TIED`/`INCONCLUSIVE`, verified by planted slowdowns (`R3-000037`) and planted no-ops (`R3-000038`), plus automated `check_citations.py` verification.

**Five structural blind spots discovered in the implementation & protocol:**
1. **Byte-identical A/A nulls (`run.rs:342-344`) are blind to binary/code layout variance (*Stabilizer* effect).** Comparing a binary to an identical copy measures OS/host jitter only — zero `.text`/BTB/μop-cache/page-coloring shift. **Smoking guns already in the ledgers:** in `R3-000045`, a patch strictly inside `index_reader/lazy.rs` shifted completely untouched `decode` to **`0.9776 [0.9563, 0.9957]`** (wholly below 1.0); in `R3-000033`, untouched `decode/vint_decode` shifted to **`1.0273 [1.0101, 1.0499]`** (wholly above 1.0); in `L000013`, `A.r3` vs `A.inline` shifted `-6.1%` against a `0.009%` null band. Only the `5%` floor (`THRESHOLD_FLOOR = 0.05`, `stats.rs:10`) saved the project from false `WON`s.
2. **PMU counters are collected and thrown away.** `session.rs:24,193` runs `perf stat -e cycles:u,instructions:u`, dumps it into the ledger, and `verdicts.rs` ignores it — deciding entirely on Criterion wall time on a `powersave` Zen 5 APU subject to turbo/PPT thermal shifts. Meanwhile `host.rs:16-17,160` hardcodes Zen 5 topology (`SIBLING_OFFSET = 16`, cores `2..=15`, `FIXED_CORE = 5`) and gates on 1-minute `/proc/loadavg` (`load1 > 4.0`), which misses short bursts and LLC/DRAM contention.
3. **Statistical edge defects:** Plain percentile bootstrap (`stats.rs:60-78`) under-covers on $n = 20$ (and $n = 5$ screens); per-case `REGRESSION` (`verdicts.rs:191-199`) tests 31–47 individual cases against the aggregate threshold $T$ with zero multiple-testing correction; treating a single night's null band $b$ as fixed for 7–14 days ignores 2× night-to-night swings (`R2-000018` `0.0813` vs `R2-000022` `0.0416`).
4. **`bench` profile ≠ `release` (FatLTO).** All Round 2–3 measurements built with `--profile bench` (debug info on, no FatLTO/`cgu=1`). `D3-31` showed that merely enabling `CARGO_PROFILE_BENCH_DEBUG=true` shifted `arrow_writer`'s `.text` by **21 KB**. Inlining and drop-glue behavior in production release builds can diverge materially.
5. **Governance & semantic/policy gaps:**
   * *Controllers drift under friction:* Round 1 raised retry caps from 3→5 and cut waits from 60 min → 9.6 min (`L000012–16`); Round 2 had three unratified controller calls (`R30`, `R31`, `R32`); Round 3 excluded an aborted null from the 3-try cap (`D3-41`) and allowed a post-screen formatting-only commit (`D3-38`, `D3-39`) that broke binary sha256 provenance between screen and confirm. **Invariants that held were the ones compiled into code**, not written in prose.
   * *Security policy caught only by luck — and self-contradictory rules:* In Slot 1 (`D3-33`), Attempt 1 (`FxHashMap`, screened `0.5276`) violated CQLite's security policy forbidding non-keyed hashers on untrusted strings; only an independent read-only LLM reviewer caught it. Meanwhile, Round 2's rule says *"replace SipHash on hot maps"* while Round 3's winning fix *kept SipHash on a hot map* — an unresolved trust-domain contradiction. Correctness remained *"tested only"* (zero Kani/Miri/differential fuzzing even for Slot 4's `ShortKey` injectivity).

---

## Part II: Council Critique of Round 4 (`docs/specs/2026-12-19-round-4-design.md`)

### What Round 4 Gets Right
* **Prunes falsified overhead:** Drops pre-registered ratio predictions (1/9 held), static AST detectors (0 hot sites found), and heavy per-fix research write-ups in day-to-day mode.
* **Adds `ws0` end-to-end measurement (§5.1, §5.5):** Forces every PR to report whether a 4M-row, 2.8 GB streaming read actually moved.
* **Decouples daytime iteration from overnight confirmation (§6):** Stops humans from babysitting 03:00 UTC shell scripts.

### Six High-Severity Risks the Council Flags

| # | Risk in Round 4 Spec | Evidence / Failure Mechanism | Required Mitigation |
|---|---|---|---|
| **1** | **Daytime `instructions:u` (-5%) screen (§5.3) contradicts Round 1 & invites reward hacking** | Round 1 §8 explicitly warned *"Do not gate on instruction count"* (`B.rust` cut instructions 42% and TIED `0.983`). Remaining CQLite wins (allocator, cache, layout) often leave instructions flat or higher. Worse, letting the fixing agent self-declare a *"memory exception"* is an LLM reward-hacking magnet, and wrapping Criterion in `perf stat` (§10) is broken if Criterion adapts iteration counts between `base` and `cand`. | Replace with a **fixed-iteration multi-counter PMU vector** (`instructions:u`, `branch-misses:u`, `L1/LLC-load-misses:u`, `alloc_count`), and require the **independent reviewer** (never the fixer) to approve any screen bypass. |
| **2** | **Microbenchmark-only PR bar (§5.5)** | Allowing a PR whenever a Criterion microbench wins and `ws0` merely *doesn't regress* institutionalizes optimizing degenerate microbenches (10-key maps, legacy paths) with 0% real speedup. | Gate CQLite PRs on **`ws0` (or a real BTI/LZ4 scan) winning**, OR explicitly label microbench-only PRs and require a prior `bench-truth` reachability check proving production relevance. |
| **3** | **Overfitting custom tooling to a tapped-out mine (§4 Approach A)** | `docs/PROGRESS.md` admits *"the easy CQLite hot spots are now taken."* Building bespoke CQLite `loop/` scripts just as CQLite hits `H3` (31% diffuse allocator) and `H4` (public API) risks building mining gear for an exhausted vein. | Refactor `round3/referee` directly into a clean config-driven crate (`benchref.toml`) — ~3–5 extra days over `loop/` — with CQLite as its first config. |
| **4** | **Shared-host Stockholm syndrome (§3, §6)** | Round 2 lost 8 runs to `NOISE_GATE_FAILED`; Round 3's Nights 1–2 were quiet for **<2 of 10 hours** (`D3-30`) due to neighbor `cargo test`/`arena` builds. A systemd timer just automates watching the noise gate fail at 03:00 UTC, and doubling null TTL from 7→14 days (§5.4) risks silent regime drift. | Move confirmation onto a dedicated/isolated core box (`isolcpus`) or ephemeral bare-metal runner; adopt **sequential adaptive stopping** to cut run durations 3–5×. |
| **5** | **Measuring `bench` instead of `release` (FatLTO) + byte-identical nulls** | Inlining/drop-glue differs under FatLTO + `cgu=1` (`D3-31` showed debuginfo alone shifts `.text` 21 KB), and byte-identical nulls miss 2–3% layout shifts (`R3-000045`, `R3-000033`). | Build confirmation binaries with production `release` flags (LTO, `cgu=1`, `panic=abort`) and add **layout-randomized nulls** (`--shuffle-sections` / `--symbol-ordering-file`). |
| **6** | **No pre-screen hygiene gate & no semantic/envelope gate** | Formatting failure broke binary provenance in Slot 1 (`D3-38/39`); DoS policy violation was caught only by prose luck (`D3-33`); cliff regimes (`>256` types, `>16B` keys, misses) go unmeasured. | Enforce `cargo fmt --check` + `clippy` + unit tests **before** screening. Add automated differential fuzzing/Kani + cliff stress tests before auto-merge is ever considered. |

---

## Part III: Where the Council Disagreed (Key Fault Lines)

Good advisory councils do not paper over real architectural trade-offs. Four productive tensions emerged:

### Fault Line 1: Are Automated Detectors Dead, or Did Round 3 Just Use the Wrong Compiler Layer?
* **Pragmatic Agent-Loop View (Lindqvist):** Round 3's detector delivered **0/1,241** hot sites in CQLite and **0/48** in `arrow-rs`, while the fresh-profile loop won every time. Stop building brittle pattern-matchers; let frontier models read fresh profiles.
* **Compiler/PL Counter-Argument (Rostova, Subramanian):** Declaring detectors dead based on Round 3 is scientifically invalid. Round 3 built a **`syn` AST parser** with a hand-rolled toy resolver that missed **99.92% of `arrow_writer`'s hashing** (attributing only 136–174 of ~222,000 samples — up to `38.21%` of `struct_non_null/default` — because ~106k hit unresolved receivers and ~90k hit out-of-line callees). Compiler-native signals (**LLVM Optimization Remarks, LLVM PGO value-profiling, Rust v0 symbol/MIR type resolution, and `rustdoc` JSON visibility**) have **0% unresolved receivers** and zero macro blind spots.
* **Council Resolution:** **Drop brittle AST pattern rules; build compiler-native *diagnostic dossiers* instead.** Do not try to hardcode a static catalogue of "bad patterns" — instead, extract exact compiler facts (monomorphized types, inline-cost rejections, register spills, PGO `memop` length histograms, allocation lifetimes, `pub` vs private visibility) and hand that structured X-ray to the LLM agent.

### Fault Line 2: Standalone "Performance Referee" Product vs. Full Optimization Co-Compiler?
* **Referee-First View (Vance, Lindqvist):** Every team using Claude Code, Codex, or Cursor right now is drowning in hallucinated AI speedups. Ship the zero-LLM **Referee (`benchref` CLI + MCP + GitHub Action)** first — it is already 80% built, language-agnostic, immediately useful, and uniquely differentiated from Valgrind simulators (CodSpeed) and naive stopwatches (Criterion/hyperfine).
* **Full-Stack Optimizer View (Rostova, Takahashi, Subramanian):** A stopwatch alone doesn't help an agent crack CQLite's 31% allocator wall (`H3`) or prove a data-representation change is safe (`ShortKey`, TLS memo). Without better profiling (`heapscope`, `optgap`, `TMA`) and semantic/envelope verification (`VeriGate`), agents will just get rejected by the Referee faster.
* **Council Resolution:** **Referee as the standalone core; Diagnostics & Verification as composable modules.** Ship `benchref` as an independent, zero-LLM foundation immediately, then layer Diagnostic Lenses (`heapscope`, `optgap`, `bench-truth`) and Verification Gates (`VeriGate`, adversarial envelopes) around it as modular subcommands/MCP tools.

### Fault Line 3: Statistical Honesty vs. Semantic & Envelope Trust
* **Systems/Stats Pragmatism (Vance, Takahashi):** On real workloads (`ws0`), statistical honesty + working-set reality checks + existing test suites already deliver massive value; full formal verification (Kani) can be heavy on async/IO-rich storage engines.
* **PL/Verification Pushback (Subramanian):** Every optimization `machsmith` actually won with was a representation or staging transform that introduced hidden assumptions (DoS surface, memory growth, key-length cliffs, cache eviction). Existing unit tests did not catch `D3-33` (DoS policy) or test >16B keys / >256 types.
* **Council Resolution:** **Tiered Verification by Boundary.** Mandate lightweight **policy lints + adversarial cliff benchmarks** (auto-derived from diff constants like `16`, `256`) on *every* PR, and trigger **Kani / `proptest` differential equivalence** specifically on encapsulated pure/ADT boundaries (like `ShortKey` or memoized decoders) where proofs take seconds.

### Fault Line 4: Tactical CQLite Wins Now vs. General Tool Architecture?
* **Council Resolution:** Spend **Days 1–3** landing CQLite PRs #4731 and #4732 and running **one** fresh `ws0` + `read` + allocator-counterfactual profile of post-merge `main`. Do *not* fork `round3/` into a CQLite-hardcoded `loop/`; extract `benchref` with a declarative `benchref.toml` right away so CQLite is dogfood target #1 and a second Rust repo (`arrow-rs` unfiltered / `datafusion` / `polars`) can plug in with zero code changes.

---

## Part IV: Out-of-the-Box Tool Concepts (The Council's Portfolio)

The council generated **12 concrete, unconventional tool concepts** across four tracks. Below is the complete portfolio and comparative evaluation.

### Track A — The Performance Truth Oracle (Measurement & Governance)

1. **`benchref` (Zero-LLM CLI + MCP Server + `verify-pr` CI Action)** *(Lindqvist, Vance)*  
   Extract `round3/referee` + `check_citations.py` into a language-agnostic Rust binary & 4-tool MCP server (`null`, `screen`, `confirm`, `pr_block`) configured via `benchref.toml` (adapters for Criterion, generic JSON timers like `ws0`, Go `testing.B`, `hyperfine`, `pytest-benchmark`). Its killer CI hook, **`benchref verify-pr`**, parses every speedup number in a PR body and fails CI unless backed by a clean-tree, pinned-referee ledger artifact — making AI benchmark hallucination unmergeable.
2. **Mini-Stabilizer Layout-Randomized Nulls + Sequential Stopping (mSPRT)** *(Vance, Rostova)*  
   Upgrade the Referee's engine in two transformative ways: (a) replace byte-identical A/A nulls with $K$ semantically identical links using `-Wl,--shuffle-sections=<seed>` / `lld --symbol-ordering-file` so $b$ captures true binary-layout variance (closing the `R3-000045`/`R3-000033` blind spot); (b) replace fixed 20/40-session runs with **anytime-valid confidence sequences (mSPRT / group-sequential bootstrap)** so huge wins (`0.44×`, `0.61×`) or obvious regressions terminate cleanly in 4–6 sessions, cutting confirmation wall time by 3–5×.
3. **`SimScreen` — Ledger-Calibrated Multi-Counter Daytime Screening** *(Vance)*  
   Replace Round 4's flawed `instructions:u` cutoff with a **fixed-iteration** screen collecting a load- and frequency-invariant PMU vector $\mathbf{x} = (\text{Inst}, \text{BrMiss}, \text{L1DMiss}, \text{LLCMiss})$ (plus exact `alloc_count`), scored by a host-calibrated ridge model $\hat{C}(\mathbf{x}) = \mathbf{w}^\top \mathbf{x}$ fitted automatically from the host's own confirmed Referee ledger. Captures cache/branch/layout wins without an LLM honor-system bypass.
4. **`BareRef` — Ephemeral Bare-Metal "Referee-as-a-Service"** *(Lindqvist)*  
   Eliminate shared-host noise (the #1 operational killer across all 3 rounds) via a lightweight GitHub App / self-hosted `isolcpus` LAN daemon or on-demand `.metal` runner triggered by a `perf-certify` PR label. Runs `benchref` in 15–25 minutes *during the daytime* on an isolated frequency-locked core and posts a signed Performance Certificate — occupying the empty middle ground between noisy cloud VMs and cache-blind Valgrind simulators (CodSpeed).

### Track B — Compiler-Native & Microarchitectural Intelligence

5. **`optgap` — Profile-Weighted LLVM Optimization Remarks & MIR Dossier** *(Rostova)*  
   Compile the target in its **actual `release` (FatLTO) profile** with LLVM YAML pass remarks (`inline`, `gvn`, `licm`, `sroa`, `loop-vectorize`, `regalloc`, `shrink-wrap`) + Rust v0 monomorphized symbol extraction, joined with LBR call-graph PMU weights. Hands the LLM exact compiler truth: *"RegAlloc spilled 3 callee-saved regs at entry due to 0.08% cold `memcpy` blocking `ShrinkWrap`"*, or *"Your diff raised `lookup_partition` `InlineCost` from 240 → 365 (threshold 275)"*, with **0% unresolved generic receivers**.
6. **`deabstract` — Zero-Manual-Probe PGO Value-Distribution & API-Boundary Miner** *(Rostova)*  
   Exploits **LLVM's own PGO value-profiling** (`-C profile-generate` + `llvm-profdata show --value-cutoff=0`, which already logs runtime `memcpy`/`memcmp`/`bcmp` byte-length histograms and indirect-call targets!) combined with `cargo rustdoc --output-format json` API-visibility tagging. Replaces days of hand-written `r3-probe/*` branches with automatic, exact runtime data distributions (`"99.99% of bcmp at lazy.rs:74 have len=16; field is pub(super)"`).
7. **TMA + Coz Causal Triage Engine** *(Vance)*  
   Replaces dead `P-share` predictions with (a) **Top-Down Microarchitecture Analysis (TMA)** via AMD IBS / Intel PEBS classifying every hot spot as Frontend / Bad Speculation / Backend-Memory / Backend-Core — plus *differential* counter deltas between attempt 1 and attempt 2 so the agent learns *why* an attempt tied; and (b) **Coz-style virtual speedup** experiments on multi-threaded/streaming workloads (`ws0`) to measure true end-to-end throughput elasticity before writing code.
8. **`ladder-smith` — Zero-Code Toolchain & Allocator Ceiling First** *(Rostova)*  
   Automates a strict ladder before dispatching any LLM: `release` (FatLTO + CGU=1 + `panic=abort`) → `target-cpu` → allocator swap (`mimalloc`/`jemalloc`) → PGO/AutoFDO → BOLT → automated `#[cold]`/`#[inline]`/`-Z print-type-sizes` field-reordering search. Ensures LLM budget is spent strictly on semantic/representation debt the toolchain cannot solve for free.

### Track C — Breaking the Architectural & Systems Wall

9. **`heapscope` — Lifetime-Scoped Allocation & Dataflow Attribution Profiler** *(Takahashi)*  
   Solves `H3`'s 31% flat allocator wall (where LBR left 57–61% untyped). Runs one deterministic trace build with a thin `#[global_allocator]` + DWARF symbolizer (**zero host-load noise**) that records `(alloc_site, drop_site, bytes, count)` and computes the **Least Common Ancestor (LCA) lifetime frame** for every allocation. Clusters 14 scattered `2%` malloc sites into one architectural diagnosis: *"48% of allocs are born and die inside `parse_row_data_with_offset_impl` (0% escape, peak 6.4 KB) → hoist a reusable `RowScratch` / `bumpalo` arena."*
10. **`bench-truth` — Benchmark Reality & Goodhart Auditor** *(Takahashi)*  
    Runs *before* an agent picks a target: cross-projects every microbenchmark's hot symbols onto real end-to-end workloads (`ws0`, BTI/LZ4 scans) to compute true maximum end-to-end cycle overlap, flags degenerate working sets (e.g., 10 L1-resident keys, 100% hits, 100% repeated string entropy), and extracts real data-shape invariants (e.g., chunks stitched per window = 15–20, preventing `H5` dead fast paths).
11. **`what-if-referee` — Empirical Counterfactual Ceiling Simulator** *(Takahashi)*  
    Before authorizing a 71-file refactor (like `H4`), runs 5-minute automated counterfactual experiments through the Referee: swap in a **no-free monotonic bump arena** or `mimalloc` to measure the *exact* empirical wall-clock ceiling of eliminating `H3` malloc churn; run IBS/TMA memory-vs-core stall separation to check whether removing `H4` atomics will just migrate a cache miss; or measure pre-contiguous buffers before rewriting a parser into a segmented cursor (`H5`).

### Track D — Trustworthy Semantic Synthesis & Verification

12. **`VeriGate` + Adversarial Envelope Testing ("Anti-Benchmarking") + `RustCozy`** *(Subramanian)*  
    * **`VeriGate` (Proof-Carrying Performance Diffs):** Compiler-level policy/taint rules (`forbid_unkeyed_hasher_on(tainted)`, `max_tls_bytes`, `preserve_public_semver`) fixing `D3-33` mechanically; automated Kani bounded proofs + `proptest` differential equivalence on encapsulated private boundaries; Miri checks for `unsafe`; first-class memory/TLS/build-time accounting in the ledger.
    * **Adversarial Envelope Testing + CEGIS:** Automatically parses a candidate diff's new thresholds/caps (`<= 16`, `cap == 256`, unkeyed hash) and synthesizes worst-case stress workloads (`N = 512` types, `17B`/`38B` composite keys, 100% misses, hash-flooding), feeding cliff regressions back to the agent as hard constraints and printing a **Performance Envelope Table** in the PR.
    * **`RustCozy` (Longer-Term Synthesis):** Profile-guided search over a library of *pre-verified* Rust representation combinators (small-key maps, bounded SIEVE/clock memos, scoped bump arenas, internal interners, segmented `Buf` cursors) evaluated on a multi-objective Pareto frontier (latency × memory × worst-case cliff).

### Portfolio Evaluation Matrix

| Concept | Primary Problem Solved | Feasibility (Now) | Uniqueness / Moat | Impact on Real Systems | Recommended Phase |
|---|---|---:|---:|---:|---|
| **`benchref` (CLI + MCP + `verify-pr`)** | Hallucinated AI speedups; trapped CQLite scripts | **Very High** | **Very High** | **Very High** | **Phase 1 (Core)** |
| **Layout-Randomized Nulls + mSPRT** | Blindness to 2–3% layout shifts; slow overnight runs | **High** | **Very High** | **High** | **Phase 1 (Core)** |
| **`bench-truth` + `what-if-referee`** | Microbenchmark theater; failed 71-file refactors (`H4`/`H5`) | **Very High** | **High** | **Very High** | **Phase 1–2** |
| **`heapscope` (LCA Lifetime Profiler)** | 31% flat allocator wall (`H3`) unsolvable by `perf` LBR | **Very High** | **High** | **Very High** | **Phase 2** |
| **`SimScreen` (Multi-Counter Ridge)** | Flawed `instructions:u` screen + LLM bypass loophole | **High** | **High** | **High** | **Phase 2** |
| **`optgap` + `deabstract` (LLVM/PGO)** | `syn` 99.9% miss rate; manual probe branches | **High** | **Very High** | **High** | **Phase 2–3** |
| **`VeriGate` + Adversarial Envelopes** | Policy bugs (`D3-33`), "tested only" trust gap, cliffs | **Medium-High** | **Very High** | **High** | **Phase 2–3** |
| **`BareRef` (Isolated Bare-Metal Runner)** | Shared-host noise (11+ failed runs, 22:00–08:00 trap) | **High** | **High** | **Very High** | **Phase 2–3** |
| **`ladder-smith` (Toolchain Ceiling)** | Wasting agent effort on LTO/PGO/allocator gains | **Very High** | **Medium** | **High** | **Phase 2** |
| **TMA + Coz Causal Triage** | Critical-path vs cycle-share confusion on async/OoO | **Medium** | **High** | **High** | **Phase 3** |
| **`RustCozy` (Verified Combinators)** | Automating safe cross-module representation rewrites | **Medium-Low** | **Very High** | **Very High** | **Research / v2** |

---

## Part V: Unified Architecture, SDLC Fit & Concrete Roadmap

### Where This Tool Fits in Building Software (and Why Any Performance-Critical Rust Project Benefits)

`machsmith` is **not** a compile-time step inside `cargo build` (real hardware profiling and interleaved confirmation take minutes, not seconds). Instead, it fits into the software development lifecycle at **two distinct stages**:

1. **On-Demand Performance Optimization Stage (Pre-Release / Hot-Subsystem Sprints):** Once a feature works and has a **real end-to-end workload**, teams invoke the loop: check zero-code toolchain ceilings first (`release` FatLTO, PGO, `mimalloc`) → run compiler & allocation-lifetime X-rays → dispatch Fixer + Independent Reviewer → confirm via Referee on real end-to-end workloads and worst-case stress regimes.
2. **Always-On CI / PR Performance Gate (`benchref` + `verify-pr`):** Whenever a human or AI coding agent opens a PR claiming a speedup (or touches a hot path), the Referee runs as a required merge check—blocking placebo complexity (`TIED`/`INCONCLUSIVE`), preventing silent regressions, and failing CI if any speedup claim in the PR body does not match a signed hardware ledger.

**Why this generalizes cleanly to any performance-critical Rust project:**
* Storage/query engines (CQLite, Arrow/Parquet, DataFusion, Polars, Tantivy), parsers/linters (Ruff, Oxc), proxies/networking services, codecs, and heavy CLIs all share Cargo/Criterion standardization, strict `pub` vs internal module encapsulation (ideal for safe internal representation swaps), rich compiler/allocator levers (`#[global_allocator]`, FatLTO, PGO, LLVM remarks, `rustdoc` JSON, Kani/Miri/`proptest`), and growing AI-agent PR volume.
* Once extracted behind a declarative `benchref.toml`, the Referee core, adversarial agent loop, and Rust diagnostic lenses transfer directly with zero repo-specific code—requiring only **three prerequisites** from any target project:
  1. **A realistic end-to-end workload** (preventing synthetic microbenchmark Goodharting).
  2. **A deterministic test suite** (to gate correctness before measuring).
  3. **Isolated/quiet measurement hardware** (a dedicated core/mini-PC or bare-metal CI runner).
* *(Note: the zero-LLM Referee core itself is language-agnostic and can certify C++, Go, Zig, or Python benchmarks via adapters.)*

### Four-Layer Unified Architecture

Rather than treating the council's concepts as competing bets, the council recommends unifying the highest-leverage winners into a **four-layer, zero-LLM core + pluggable lens architecture** where any AI coding agent (Claude Code, Codex, Cursor, Antigravity) interacts through clean CLI/MCP primitives:

```mermaid
flowchart TD
    subgraph L1["Layer 1: Diagnostic & Reality Lenses (Before Coding)"]
        BT["bench-truth\n(Micro vs Macro Overlap & Degeneracy)"]
        HS["heapscope\n(LCA Allocation Lifetime Clusters)"]
        OG["optgap + deabstract\n(LLVM Remarks, PGO memop Histograms, rustdoc Visibility)"]
        WI["what-if-referee + ladder-smith\n(FatLTO/PGO/Allocator & Bump-Arena Ceilings)"]
    end

    subgraph L2["Layer 2: Separated Agentic Synthesis Loop"]
        FX["Fixer Agent\n(Bounded Attempts + Pre-Screen fmt/test Hygiene)"]
        RV["Independent Read-Only Reviewer\n(Policy, Security, API Surface, Screen-Bypass Approval)"]
        NM["Negative Memory Ledger\n('Tried' Hotspots Keyed by Code Hash)"]
    end

    subgraph L3["Layer 3: Verification & Fast Triage (Daytime)"]
        VG["VeriGate\n(MIR/Policy Lints, Kani/Proptest Diff, Cliff Stress Suite)"]
        SS["SimScreen\n(Fixed-Iter Multi-Counter PMU Ridge + Alloc Count)"]
    end

    subgraph L4["Layer 4: benchref — The Performance Truth Oracle"]
        RF["Interleaved Pinned Runner\n(Release+LTO, Layout-Randomized Nulls, mSPRT Stopping)"]
        BR["Isolated Bare-Metal / Dedicated Host\n(Kills Shared-Host Noise Gate Failures)"]
        LD["Append-Only Signed Ledger + verify-pr CI Action\n(Blocks Unverified / Hallucinated Speedup Claims)"]
    end

    L1 --> FX
    NM -.-> FX
    FX --> RV
    RV --> L3
    L3 -->|"Pass Hygiene + VeriGate + SimScreen"| RF
    L3 -.->|"CEGIS Counterexample / Diff TMA Delta"| FX
    RF --- BR
    RF --> LD
    LD -->|"WON + Macro Check + Envelope Table"| PR["Merge-Ready Proof-Carrying PR"]
    LD -.->|"Update Ridge Weights & Tried Memory"| SS
    LD -.-> NM
```

### Staged Execution Roadmap

#### Stage 0 (Days 1–3): Close Round 3 & Run One Empirical Reality Check on CQLite
* Land CQLite PRs **#4731** and **#4732** through the full merge checklist (`gate-detached.sh`, `roborev`, `premerge-assert`). Update `docs/PROGRESS.md`.
* Run **one** post-merge baseline check on CQLite `main`:
  1. Profile `ws0` (4M rows, 2.8 GB) and `read` under **`release` (FatLTO)** flags.
  2. Run a 5-minute **`what-if-referee` allocator counterfactual** (swap `#[global_allocator]` to `mimalloc` and a bounded bump allocator on `read` and `ws0`) to establish the *true* wall-clock ceiling of CQLite's remaining 31% `H3` allocator bucket.
* **Exit Gate:** Know empirically whether any ≥5% non-API win even remains in CQLite `ws0`, or whether CQLite's next win requires an arena/architectural refactor.

#### Stage 1 (Weeks 1–2): Extract `benchref` v0.1 (Instead of a Hardcoded `loop/` Fork)
* Refactor `round3/referee` + `check_citations.py` into a standalone **`benchref`** Rust crate configured by **`benchref.toml`** (supporting Criterion + generic JSON timers like `ws0`), with CQLite as its first config file (`cqlite.benchref.toml`).
* Fix the 5 audited Referee defects immediately:
  1. Support `release` (LTO) build targets alongside `bench`; remove hardcoded Zen 5 core offsets (`host.rs`).
  2. Add **layout-randomized null mode** (`-Wl,--shuffle-sections` / `--symbol-ordering-file`) and label every verdict explicitly with `byte-identical-null [layout unverified]` vs `layout-randomized-null` and `microbench` vs `end-to-end`.
  3. Add **anytime-valid sequential stopping (mSPRT)** to cut confirmation runs by 3–5× on clear wins/losses.
  4. Replace per-case unadjusted regression checks with Holm-Bonferroni / FDR-aware flagging, and upgrade `stats.rs` from percentile bootstrap to studentized/BCa intervals.
  5. Enforce **`fmt`/lint/unit-test hygiene before any screening** (eliminating `D3-38/39` provenance breaks) and ship `benchref verify-pr` + a 4-tool **MCP server**.
* **Exit Gate:** `benchref` passes unit tests + planted-change calibration (`LOST`/`TIED`) on CQLite `decode` and `ws0`.

#### Stage 2 (Weeks 3–5): Break the Shared-Host Trap & Build the First Two Diagnostic Lenses
* **Kill shared-host noise:** Move confirmation off the noisy shared container onto either a reserved `isolcpus`/dedicated LAN machine or an on-demand bare-metal runner (`BareRef` prototype), ending the 22:00–08:00 window bottleneck.
* **Build `heapscope` (v0.1) + `bench-truth` (v0.1):**
  * Run `heapscope` on CQLite `ws0`/`read` to produce LCA allocation-lifetime clusters for `H3` — testing whether an agent guided by lifetime clusters can crack CQLite's 31% allocator wall via a scoped row/batch arena!
  * Run `SimScreen` (fixed-iteration `instructions:u` + `branch-misses:u` + `L1/LLC-misses:u` + `alloc_count`) with reviewer-gated bypasses instead of raw `instructions:u`.
* **Dogfood on a second active Rust codebase** (e.g., unfiltered `arrow-rs`, `datafusion`, or `polars`) using the reusable Fixer + Adversarial Reviewer + `benchref` skill.
* **Exit Gate:** ≥2 confirmed **end-to-end** wins across 2 codebases, 0 `NOISE_GATE_FAILED` nights, and 0 provenance breaks.

#### Stage 3 (Weeks 6–10): Compiler-Native Dossiers, `VeriGate`, and Open-Source Release
* Add **`optgap` + `deabstract`** (LLVM YAML pass remarks + PGO `memop` value histograms + `rustdoc` JSON visibility) to replace manual probe branches and blind flat profiles.
* Add **`VeriGate` + Adversarial Envelope Testing** (policy manifests catching `D3-33`-class DoS bugs at compile time, auto-generated cliff benchmarks for diff thresholds, and optional Kani/`proptest` equivalence on private ADT boundaries).
* Publish `benchref` (crates.io + MCP server + `benchref-action` GitHub Action) alongside an empirical paper/blog post grounded in `machsmith` Rounds 1–3: *"Why Coding Agents Lie About Performance — and the Zero-LLM Referee That Keeps Them Honest."*

---

### Immediate Amendments If Proceeding With Round 4 First
If the owner still elects to run a short Round 4 sprint on CQLite before extracting `benchref`, the council unanimously urges **five non-negotiable patch-ups** to `docs/specs/2026-12-19-round-4-design.md`:
1. **Fix §5.3 (`instructions:u` screen):** Run fixed-iteration counts (never adaptive Criterion), collect the multi-counter PMU vector + `alloc_count`, and require the **independent reviewer** (not the fixer) to approve any memory-exception bypass.
2. **Enforce pre-screen hygiene in §5.2:** Run `cargo fmt --check`, `clippy`, and fast unit tests *before* screening so screened and confirmed binary hashes never diverge again (`D3-39`).
3. **Tighten §5.5 (PR bar):** Require either a `ws0` (or BTI/LZ4 scan) `WON` verdict, or an explicit production-reachability audit — stop shipping microbench-only PRs on legacy/10-key paths.
4. **Add a `release` (FatLTO) verification check & layout-randomized null** before trusting any win smaller than 10%, and keep null TTL at 7 days (or auto-recheck via a 5-session canary) rather than stretching to 14 days.
5. **Run the `mimalloc`/bump-arena counterfactual on `H3` first** before burning overnight sessions hunting single-site micro-patches in post-merge CQLite.

---

## Part VI: Council Sign-Offs & Primary Evidence Index

* **Dr. Elena Rostova (Compilers & LLVM):** *"Machsmith disproved `syn` + hand-written assembly, not compiler-assisted optimization. Move the Referee to `release` LTO with layout-randomized nulls, run the toolchain ladder first, and feed LLMs LLVM Optimization Remarks + PGO value histograms."*
* **Prof. Marcus Vance (Performance & Statistics):** *"The Referee is already more rigorous than 99% of industrial CI rigs. Fix its byte-identical null blind spot, stop discarding PMU counters, kill the `instructions:u` screen trap, and ship it as the language-agnostic Performance Truth Oracle every coding agent needs."*
* **Dr. Priya Subramanian (PL, Synthesis & Verification):** *"Statistical rigor without semantic and envelope verification is half a tool. Every win here was a data-representation transform with unmeasured memory, DoS, or cliff trade-offs. Pair the Referee with Proof-Carrying Performance Diffs and Adversarial Envelope Testing."*
* **Dr. Kenji Takahashi (Systems & Storage Architecture):** *"Three microbenchmark wins and 0% `read` speedup is the clearest possible signal that local patching is tapped out. Flip the bar to end-to-end scans and build lifetime-scoped allocation attribution (`heapscope`) and counterfactual ceilings (`what-if-referee`) to crack the 31% allocator wall."*
* **Dr. Sarah Lindqvist (DevTools & Agentic SE):** *"Machsmith's accidental breakthrough is an anti-hallucination verification loop for AI performance engineering. Don't bury it in a CQLite cron script on a noisy shared box—extract `benchref` + `verify-pr` now, liberate it onto isolated hardware, and make CQLite its first config."*

### Key Evidence Cited
* Project progress & win summary: `docs/PROGRESS.md`
* Round 1 (LLM assembly vs compiler): `docs/results/2026-11-llm-asm-experiment.md` (`L000012`–`L000016`), `experiment/candidates/vint/BRIEF/A.r3.s`, `experiment/candidates/vint/rust/attempt-01.rs`
* Round 2 (source-level hotspots): `docs/results/2026-11-round-2-cqlite-hotspots.md` (`R2-000004`–`R2-000052`), `docs/rules/proposals/per-cell-arc-str-clone.md`, `round2/DECISIONS.md` (`R16`–`R33`)
* Round 3 (generalization & prediction): `docs/results/2026-12-round-3-rules-that-generalise.md` (`R3-000001`–`R3-000046`), `round3/DECISIONS.md` (`D3-1`–`D3-48`), `round3/results/profile/cqlite/HOTSPOTS.md`, `round3/results/profile/cqlite/H3-regroup.md`, `round3/results/profile/arrow-rs/HOTSPOTS.md`, `round3/results/detector/arrow-rs-f90e0613/SUMMARY.md`, `round3/results/detector/cqlite-d2ae6d8d/SUMMARY.md`
* Referee & detector code audited: `round3/referee/src/{run.rs,session.rs,stats.rs,verdicts.rs,host.rs,ledger.rs,criterion.rs}`, `round3/detector/README.md`
* Current Round 4 plan: `docs/specs/2026-12-19-round-4-design.md`
