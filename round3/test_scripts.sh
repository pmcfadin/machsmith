#!/usr/bin/env bash
# Tests for the codebase handling of env.sh, build.sh, test.sh and profile.sh (round 3 Task 2).
# Builds and tests a tiny fixture crate in a temp dir through build.sh and test.sh, using the
# script-test switch R3_SCRIPT_TEST_DIR, so nothing real is built, measured or recorded.
# Needs a referee binary for test.sh's ledger append: $R3_BIN, default work/target/r3-dev/debug/r3
# (`msx_cargo r3-dev build`). Never the pinned work/target/r3-tool.
set -u
HERE=$(cd "$(dirname "$0")" && pwd)
. "$HERE/env.sh"
r3_require_unlocked || exit 1
R3DEV=${R3_BIN:-$MSX_WORK/target/r3-dev/debug/r3}
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
fails=0
ok() { echo "PASS: $1"; }
bad() { echo "FAIL: $1 ($2)"; fails=$((fails+1)); }
# run <cmd...>: sets $rc $out $err
run() { "$@" >"$T/out" 2>"$T/err"; rc=$?; out=$(cat "$T/out"); err=$(cat "$T/err"); }
# expect <name> <rc> <stderr pattern>
expect() {
    if [ "$rc" -ne "$2" ]; then bad "$1" "exit $rc, want $2; stderr: $err"; return; fi
    if [ -n "${3:-}" ] && [[ $err != *$3* ]]; then bad "$1" "stderr lacks '$3': $err"; return; fi
    ok "$1"
}
real_ledger_before=$(sha256sum "$R3_LEDGER" 2>/dev/null || echo absent)

# ---- env.sh helpers on the real codebases.json ----
run r3_require_workload cqlite partition_lookup; expect "cqlite has partition_lookup" 0
run r3_require_workload arrow-rs metadata;       expect "arrow-rs has metadata" 0
run r3_require_workload arrow-rs read;           expect "read is not an arrow-rs workload" 1 "not a workload of codebase arrow-rs"
run r3_require_workload cqlite arrow_writer;     expect "arrow_writer is not a cqlite workload" 1 "not a workload of codebase cqlite"
run r3_require_workload scylla read;             expect "unknown codebase" 1 "unknown codebase 'scylla'"
run r3_require_codebase "";                      expect "empty codebase" 1 "unknown codebase"
[ "$(r3_cb cqlite .package)" = cqlite-core ] && [ "$(r3_cb arrow-rs .package)" = parquet ] && ok "packages" || bad "packages" "$(r3_cb cqlite .package) $(r3_cb arrow-rs .package)"
[ "$(r3_cb cqlite .features)" = "cli-helpers,bench-internals" ] && ok "cqlite features" || bad "cqlite features" "$(r3_cb cqlite .features)"
[ "$(r3_cb_path cqlite clone)" = "$MSX_WORK/cqlite-r3" ] && [ "$(r3_cb_path arrow-rs worktrees)" = "$MSX_WORK/arrow-rs-r3-wt" ] && ok "clone and worktree paths" || bad "paths" "$(r3_cb_path cqlite clone)"
DS=/home/dev/projects/machsmith/work/cqlite-datasets-r3   # D3-14
[ "$(r3_cb_env cqlite)" = "CQLITE_DATASETS_ROOT=$DS" ] && ok "cqlite bench env" || bad "cqlite bench env" "$(r3_cb_env cqlite)"
# D3-14, one test for the four places the root is fixed or read: the referee's constant,
# codebases.json, what env.sh exports (whatever the caller had), and what preflight.sh pins.
ds_rust=$(sed -n 's/^pub const DATASETS_ROOT: &str = "\(.*\)";$/\1/p' "$HERE/referee/src/run.rs")
ds_cfg=$(jq -r .cqlite.env.CQLITE_DATASETS_ROOT "$HERE/codebases.json")
ds_env=$(CQLITE_DATASETS_ROOT=/somewhere/else bash -c ". '$HERE/env.sh'; echo \"\$CQLITE_DATASETS_ROOT\"")
jq '.cqlite.base_commit = "0123456789abcdef0123456789abcdef01234567"' "$HERE/codebases.json" > "$T/real-with-base.json"
ds_pre=$(CQLITE_DATASETS_ROOT=/somewhere/else R3_SCRIPT_TEST_DIR="$T" R3_PREFLIGHT_CODEBASES="$T/real-with-base.json" R3_PREFLIGHT_LOCK="$T/pf-lock" bash "$HERE/preflight.sh" cqlite 2>&1 >/dev/null | sed -n "s/.*pinned value is '\(.*\)'$/\1/p")
if [ "$ds_rust" = "$DS" ] && [ "$ds_cfg" = "$DS" ] && [ "$ds_env" = "$DS" ] && [ "$ds_pre" = "$DS" ]; then ok "one dataset root in the referee, codebases.json, env.sh and preflight.sh"
else bad "one dataset root in four places" "referee=$ds_rust config=$ds_cfg env.sh=$ds_env preflight=$ds_pre"; fi
if command grep -n 'projects/cqlite/test-data' "$HERE"/*.sh "$HERE"/*.py "$HERE"/codebases.json "$HERE"/referee/src/*.rs "$HERE"/referee/src/bin/*.rs "$HERE"/README.md | command grep -v 'test_scripts.sh\|test_preflight.sh' >"$T/hits"; then
    bad "round 2's dataset root is named nowhere" "$(cat "$T/hits")"; else ok "round 2's dataset root is named nowhere"; fi
# test.sh exports the codebase's environment before either mode runs (the CQLite gate included)
exp_line=$(command grep -n 'done < <(r3_cb_env "\$cb")' "$HERE/test.sh" | head -n 1 | cut -d: -f1)
mode_line=$(command grep -n '^if \[ "\$mode_cfg" = command \]; then' "$HERE/test.sh" | cut -d: -f1)
[ -n "$exp_line" ] && [ -n "$mode_line" ] && [ "$exp_line" -lt "$mode_line" ] && ok "test.sh takes the gate's environment from codebases.json" || bad "test.sh gate environment" "export at ${exp_line:-none}, mode branch at ${mode_line:-none}"

# ---- case filters and bench directory (D3-17) ----
[ "$(r3_cb_filter arrow-rs arrow_writer)" = '/default$' ] && [ -z "$(r3_cb_filter arrow-rs metadata)" ] && [ -z "$(r3_cb_filter cqlite read)" ] && ok "r3_cb_filter" || bad "r3_cb_filter" "$(r3_cb_filter arrow-rs arrow_writer)"
[ "$(r3_cb_filter arrow-rs arrow_reader)" = '^arrow_array_reader/(Int32Array|BooleanArray|StringArray|FixedLenByteArray\(2\)|struct/Int32Array|ListArray/StringList)/' ] && ok "arrow_reader filter is D3-17's" || bad "arrow_reader filter" "$(r3_cb_filter arrow-rs arrow_reader)"
[ "$(r3_cb_cwd arrow-rs)" = "$MSX_WORK/arrow-rs-r3/parquet" ] && [ "$(r3_cb_cwd cqlite)" = "$MSX_WORK/cqlite-r3" ] && ok "r3_cb_cwd (bench_cwd, else the clone)" || bad "r3_cb_cwd" "$(r3_cb_cwd arrow-rs)"
[ "$(r3_target_root bench cqlite)" = "$MSX_WORK/target/r3-bench-cqlite" ] && [ "$(r3_target_root test arrow-rs)" = /home/dev/.cache-dev/targets/machsmith-r3/r3-test-arrow-rs ] && ok "r3_target_root" || bad "r3_target_root" "$(r3_target_root bench cqlite) $(r3_target_root test arrow-rs)"

# profile.sh's case listing, on a stand-in for Criterion's `--bench --list [regex]` that truncates
# ids over 100 characters as Criterion does
long=$(printf 'grp/%0100d' 7)
cat > "$T/listbench" <<LB
#!/usr/bin/env bash
[ "\$1" = --bench ] && [ "\$2" = --list ] || exit 3
pwd > "$T/listbench.cwd"
while IFS= read -r id; do
    [ -n "\$id" ] || continue
    if [ -z "\${3:-}" ] || [[ \$id =~ \$3 ]]; then
        [ "\${#id}" -le 100 ] || id="\${id:0:97}..."
        echo "\$id: benchmark"
    fi
done <<'IDS'
g/Fixed(2)/plain, no NULLs
g/Fixed(2)/plain, half NULLs
g/Fixed(16)/plain, no NULLs
h/a.b
h/aXb
$long
IDS
LB
chmod +x "$T/listbench"
lc() { ( PROFILESH_SOURCE_ONLY=1 . "$HERE/profile.sh"; set +e; list_cases "$@" ); }
run lc "$T/listbench" '^g/Fixed\(2\)/'
[ "$rc" -eq 0 ] && [ "$out" = "$(printf 'g/Fixed(2)/plain, no NULLs\ng/Fixed(2)/plain, half NULLs')" ] && ok "list_cases applies a regex filter with escaped parentheses" || bad "list_cases regex filter" "rc=$rc out=$out err=$err"
run lc "$T/listbench" '^h/'
[ "$rc" -eq 0 ] && [ "$(wc -l <<<"$out")" = 2 ] && ok "list_cases: an id with a regex metacharacter is selected exactly (h/a.b is not h/aXb)" || bad "list_cases exact ids" "rc=$rc out=$out err=$err"
run lc "$T/listbench" ''
expect "list_cases refuses a truncated id" 1 "is truncated by --list"
run lc "$T/listbench" '^grp/'
expect "list_cases refuses a truncated id under a filter that keeps it" 1 "is truncated by --list"
run lc "$T/listbench" '^nothing'
expect "list_cases refuses an empty listing" 1 "lists no benchmark cases"
( PROFILESH_SOURCE_ONLY=1 . "$HERE/profile.sh"; [ "$(escape_regex 'a(2)/b.c[d]|e+f*g?h^i$j{k}\')" = 'a\(2\)/b\.c\[d\]\|e\+f\*g\?h\^i\$j\{k\}\\' ] ) && ok "escape_regex escapes every metacharacter" || bad "escape_regex" "$( PROFILESH_SOURCE_ONLY=1 . "$HERE/profile.sh"; escape_regex 'a(2)/b.c[d]|e+f*g?h^i$j{k}\')"
# the pinned arrow-rs binaries, `--list` only (no benchmark runs): D3-17's counts, none truncated
AB=$MSX_WORK/r3-bins/arrow-rs/f90e061326bd
if [ -x "$AB/arrow_reader" ] && [ -d "$(r3_cb_cwd arrow-rs)" ]; then
    alist() { ( cd "$(r3_cb_cwd arrow-rs)" && "$AB/$1" --bench --list ${2:+"$2"} 2>/dev/null | sed -n 's/: benchmark$//p' ); }
    n_r=$(alist arrow_reader "$(r3_cb_filter arrow-rs arrow_reader)" | wc -l)
    n_w=$(alist arrow_writer "$(r3_cb_filter arrow-rs arrow_writer)" | wc -l)
    n_m=$(alist metadata "" | wc -l)
    [ "$n_r $n_w $n_m" = "47 29 16" ] && ok "arrow-rs filtered listings are 47, 29 and 16 cases" || bad "arrow-rs filtered listings" "$n_r $n_w $n_m"
    trunc=$( { alist arrow_reader "$(r3_cb_filter arrow-rs arrow_reader)"; alist arrow_writer "$(r3_cb_filter arrow-rs arrow_writer)"; alist metadata ""; } | command grep -c '\.\.\.$')
    [ "$trunc" = 0 ] && ok "no filtered arrow-rs id is truncated" || bad "no filtered arrow-rs id is truncated" "$trunc"
    run bash -c "cd '$(r3_cb_cwd arrow-rs)' && PROFILESH_SOURCE_ONLY=1 . '$HERE/profile.sh'; set +e; list_cases '$AB/arrow_reader' \"\$(r3_cb_filter arrow-rs arrow_reader)\" | wc -l"
    [ "$out" = 47 ] && ok "list_cases: every filtered arrow_reader id is selected by its exact regex" || bad "list_cases on arrow_reader" "out=$out err=$err"
    run bash -c "cd '$(r3_cb_cwd arrow-rs)' && PROFILESH_SOURCE_ONLY=1 . '$HERE/profile.sh'; set +e; list_cases '$AB/arrow_reader' ''"
    expect "list_cases refuses unfiltered arrow_reader (three truncated ids)" 1 "is truncated by --list"
    run bash -c "PROFILESH_SOURCE_ONLY=1 . '$HERE/profile.sh'; set +e; list_cases '$AB/metadata' ''"
    expect "metadata lists nothing outside its bench directory" 1
else
    echo "SKIP: arrow-rs pinned binaries not present ($AB)"
fi
[ "$(r3_cb arrow-rs .base_commit)" = f90e061326bd821a7af09281d9e92de6f3b603d9 ] && [[ "$(r3_cb cqlite .base_commit)" =~ ^([0-9a-f]{40})?$ ]] && ok "base commits (cqlite: null until Task 6, then 40 hex)" || bad "base commits" "$(r3_cb arrow-rs .base_commit)"

# ---- argument checks (no side effects) ----
run bash "$HERE/build.sh" cqlite HEAD;                 expect "build.sh arg count" 2 "usage: build.sh <codebase> <rev> <bench>"
run bash "$HERE/build.sh" scylla HEAD read;            expect "build.sh unknown codebase" 2 "unknown codebase 'scylla'"
run bash "$HERE/build.sh" arrow-rs HEAD read;          expect "build.sh workload of another codebase" 2 "not a workload of codebase arrow-rs"
run bash "$HERE/profile.sh" cqlite /bin/true read;     expect "profile.sh arg count" 2 "usage: profile.sh <codebase> <bin> <workload> <tag>"
run bash "$HERE/profile.sh" scylla /bin/true read A;   expect "profile.sh unknown codebase" 2 "unknown codebase 'scylla'"
run bash "$HERE/profile.sh" arrow-rs /bin/true read A; expect "profile.sh workload of another codebase" 2 "not a workload of codebase arrow-rs"
run bash "$HERE/test.sh" HEAD;                         expect "test.sh arg count" 2 "usage: test.sh <codebase> <rev>"
run bash "$HERE/test.sh" scylla HEAD;                  expect "test.sh unknown codebase" 2 "unknown codebase 'scylla'"

# ---- no script builds the referee, and only the pinned one is used ----
# every script under round3/ except detector/ (frozen) and cargo's target dirs
mapfile -t scripts < <(find "$HERE" \( -name detector -o -name target \) -prune -o -type f \( -name '*.sh' -o -name '*.py' \) -print | sort)
tool='r3-''tool'   # split, so that this file does not match itself
if command grep -nE "^[^#]*(msx_cargo +$tool|CARGO_TARGET_DIR=[^ ]*$tool|cargo +(build|b|install)\b.*r3_referee)" "${scripts[@]}" >"$T/hits"; then
    bad "no script builds the referee" "$(cat "$T/hits")"; else ok "no script builds the referee (${#scripts[@]} scripts scanned)"; fi
[ "${#scripts[@]}" -ge 15 ] && printf '%s\n' "${scripts[@]}" | command grep -q '/probe/test_probe.sh$' && ! printf '%s\n' "${scripts[@]}" | command grep -q '/detector/' \
    && ok "the scan covers every script outside detector/" || bad "scan coverage" "${#scripts[@]}: ${scripts[*]}"
echo 'msx_cargo r3-''tool build -p r3_referee' > "$T/would-build.sh"
command grep -qE "^[^#]*(msx_cargo +$tool|CARGO_TARGET_DIR=[^ ]*$tool|cargo +(build|b|install)\b.*r3_referee)" "$T/would-build.sh" && ok "the scan would catch a referee build" || bad "the scan would catch a referee build" "no match"
# Outside script-test mode another referee than the pinned one is refused, by every script, before
# anything else happens (so these calls on a real codebase can never start a suite or a profile).
run env R3_BIN="$T/some-r3" bash "$HERE/test.sh" cqlite HEAD
expect "test.sh refuses a non-pinned referee outside script-test mode" 1 "is not the pinned referee"
[ ! -e "$MSX_WORK/r3-gate/cqlite" ] || [ -z "$(find "$MSX_WORK/r3-gate/cqlite" -newer "$T/would-build.sh" 2>/dev/null | head -n 1)" ] && ok "the refused test.sh left nothing behind" || bad "the refused test.sh left nothing behind" "new files under work/r3-gate/cqlite"
( unset R3_BIN R3_SCRIPT_TEST_DIR; [ "$(r3_referee_bin x)" = "$MSX_WORK/target/r3-tool/debug/r3" ] ) && ok "r3_referee_bin is the pinned path by default" || bad "r3_referee_bin default" "$(unset R3_BIN; r3_referee_bin x 2>&1)"
base_var='R3_''BASE'
! command grep -q "$base_var\|r3_require_""base" "$HERE"/*.sh "$HERE/README.md" && ok "$base_var is gone: the base commit is in codebases.json only" || bad "$base_var is gone" "$(command grep -n "$base_var" "$HERE"/*.sh "$HERE/README.md" | head -3)"
# profile.sh lists its cases (and stops on a truncated id) before the quiet wait and before host.json
l_list=$(command grep -n '^list_cases "\$bin" "\$filter" > ' "$HERE/profile.sh" | cut -d: -f1)
l_quiet=$(command grep -n 'quiet-wait)' "$HERE/profile.sh" | cut -d: -f1)
l_host=$(command grep -n '> "\$out/host.json"' "$HERE/profile.sh" | cut -d: -f1)
[ -n "$l_list" ] && [ -n "$l_quiet" ] && [ -n "$l_host" ] && [ "$l_list" -lt "$l_quiet" ] && [ "$l_list" -lt "$l_host" ] && ok "profile.sh lists cases before the quiet wait and host.json" || bad "profile.sh order" "list=$l_list quiet=$l_quiet host=$l_host"

# ---- fixture codebase: a crate with one bench target and one test ----
[ -x "$R3DEV" ] || { bad "referee development binary" "$R3DEV missing: run msx_cargo r3-dev build -p r3_referee, or set R3_BIN"; echo "$fails failed"; exit 1; }
fx=$T/fx-clone
mkdir -p "$fx/benches" "$fx/src"
cat > "$fx/Cargo.toml" <<'TOML'
[package]
name = "fixpkg"
version = "0.1.0"
edition = "2021"

[features]
extra = []

[[bench]]
name = "wl"
harness = false

[workspace]
TOML
cat > "$fx/benches/wl.rs" <<'RS'
fn main() {
    let extra = if cfg!(feature = "extra") { " extra" } else { "" };
    println!("wl{extra}");
}
RS
cat > "$fx/src/lib.rs" <<'RS'
pub fn one() -> u32 { 1 }
#[cfg(test)]
mod tests {
    #[test]
    fn one_is_one() { assert_eq!(super::one(), 1); }
}
RS
printf 'target\n.cargo\n' > "$fx/.gitignore"
(cd "$fx" && cargo generate-lockfile -q) || bad "fixture Cargo.lock" "cargo generate-lockfile failed"   # build.sh builds --locked
git -C "$fx" init -q -b main && git -C "$fx" add -A && git -C "$fx" -c user.name=t -c user.email=t@example.invalid commit -q -m base
git -C "$fx" checkout -q -b bad
sed -i 's/assert_eq!(super::one(), 1)/assert_eq!(super::one(), 2)/' "$fx/src/lib.rs"
git -C "$fx" -c user.name=t -c user.email=t@example.invalid commit -q -am "a failing test"
git -C "$fx" checkout -q main
sha=$(git -C "$fx" rev-parse main)
cat > "$T/codebases.json" <<JSON
{
  "fix":    {"clone": "$fx", "worktrees": "$T/wt", "package": "fixpkg", "features": "extra", "workloads": ["wl"],
             "env": {"FIX_VAR": "from-config"}, "base_commit": null,
             "test": {"mode": "command", "command": "test \"\$FIX_VAR\" = from-config && cargo test --no-fail-fast"}},
  "fixtc":  {"clone": "$fx", "worktrees": "$T/wt-tc", "package": "fixpkg", "features": "", "workloads": ["wl"], "toolchain": "1.97.1",
             "env": {}, "base_commit": null, "test": {"mode": "command", "command": null}},
  "fixbare": {"clone": "$fx", "worktrees": "$T/wt-bare", "package": "fixpkg", "features": "", "workloads": ["wl"],
             "env": {}, "base_commit": null, "test": {"mode": "command", "command": null}}
}
JSON
st() { env R3_SCRIPT_TEST_DIR="$T" R3_BIN="$R3DEV" R3_TEST_MIN_FREE_GIB=1 R3_TEST_MIN_PROJECTS_FREE_GIB=1 "$@"; }

# test.sh never builds the referee: without one it stops at once (script-test mode, fixture codebase)
run env R3_SCRIPT_TEST_DIR="$T" R3_BIN="$T/no-such-r3" bash "$HERE/test.sh" fix main
expect "test.sh fails without the referee binary" 1 "$T/no-such-r3 is missing"
[[ $err == *"never builds"* ]] && ok "test.sh says it never builds it" || bad "test.sh says it never builds it" "$err"
[[ $err == *"SCRIPT TEST: using the referee $T/no-such-r3, NOT the pinned"* ]] && ok "test.sh says loudly when the referee is not the pinned one" || bad "loud non-pinned notice" "$err"
printf '#!/bin/sh\necho "some other tool" >&2; exit 1\n' > "$T/old-r3"; chmod +x "$T/old-r3"
run env R3_SCRIPT_TEST_DIR="$T" R3_BIN="$T/old-r3" bash "$HERE/test.sh" fix main
expect "test.sh checks ledger-append before anything long" 1 "lacks a working ledger-append"
[ ! -e "$T/wt" ] && [ ! -e "$T/target" ] && [ ! -e "$T/gate" ] && ok "a test.sh without a usable referee creates nothing" || bad "a test.sh without a usable referee creates nothing" "$(ls "$T")"

# build.sh: bins under <codebase>/<sha12>/, manifest with codebase and commit
run st bash "$HERE/build.sh" fix main wl
expect "build.sh builds the fixture bench" 0
bin=$T/bins/fix/${sha:0:12}/wl
read -r got_path got_sha <<<"$out"
[ "$got_path" = "$bin" ] && [ "$got_sha" = "$(sha256sum "$bin" 2>/dev/null | cut -d' ' -f1)" ] && ok "bin at \$R3_BINS/<codebase>/<sha12>/<bench>" || bad "bin path" "printed '$out', want $bin"
m=$bin.meta.json
if [ "$(jq -r '[.codebase, .commit, .branch, .bench, .package, .features, .sha256, .script_test] | @tsv' "$m" 2>/dev/null)" \
     = "$(printf 'fix\t%s\tmain\twl\tfixpkg\textra\t%s\ttrue' "$sha" "$got_sha")" ]; then ok "manifest carries codebase and 40-hex commit"; else bad "manifest" "$(cat "$m" 2>&1)"; fi
[ "$(jq -r 'has("cqlite_commit")' "$m" 2>/dev/null)" = false ] && ok "manifest has no cqlite_commit" || bad "manifest has no cqlite_commit" "$(cat "$m" 2>&1)"
[ "$("$bin" 2>/dev/null)" = "wl extra" ] && ok "configured features are passed" || bad "configured features are passed" "$("$bin" 2>&1)"
run st bash "$HERE/build.sh" fixbare main wl
expect "build.sh builds with empty features" 0
[ "$("$T/bins/fixbare/${sha:0:12}/wl" 2>/dev/null)" = "wl" ] && ok "empty features pass no --features" || bad "empty features" "$("$T/bins/fixbare/${sha:0:12}/wl" 2>&1)"
[ "$(jq -r '.codebase + "|" + .features' "$T/bins/fixbare/${sha:0:12}/wl.meta.json" 2>/dev/null)" = "fixbare|" ] && ok "second codebase has its own bins dir and manifest" || bad "second codebase" "$(cat "$T/bins/fixbare/${sha:0:12}/wl.meta.json" 2>&1)"

# build.sh: `toolchain` beats the checkout's rust-toolchain.toml; without it the file decides.
# The fixture file names nightly, an installed toolchain, so nothing is downloaded.
git -C "$fx" checkout -q -b tc main
printf '[toolchain]\nchannel = "nightly"\n' > "$fx/rust-toolchain.toml"
git -C "$fx" add rust-toolchain.toml && git -C "$fx" -c user.name=t -c user.email=t@example.invalid commit -q -m "pin another toolchain"
git -C "$fx" checkout -q main
tcsha=$(git -C "$fx" rev-parse tc)
run st bash "$HERE/build.sh" fixtc tc wl
expect "build.sh builds with a configured toolchain" 0
case "$(jq -r .rustc "$T/bins/fixtc/${tcsha:0:12}/wl.meta.json" 2>/dev/null)" in
    "rustc 1.97.1 "*) ok "configured toolchain beats rust-toolchain.toml" ;;
    *) bad "configured toolchain beats rust-toolchain.toml" "$(cat "$T/bins/fixtc/${tcsha:0:12}/wl.meta.json" 2>&1)" ;;
esac
run st bash "$HERE/build.sh" fixbare tc wl
expect "build.sh builds with the checkout's toolchain" 0
case "$(jq -r .rustc "$T/bins/fixbare/${tcsha:0:12}/wl.meta.json" 2>/dev/null)" in
    *nightly*) ok "no configured toolchain: the checkout's file decides" ;;
    *) bad "no configured toolchain: the checkout's file decides" "$(cat "$T/bins/fixbare/${tcsha:0:12}/wl.meta.json" 2>&1)" ;;
esac
case "$(jq -r .rustc "$m" 2>/dev/null)" in "rustc 1.97.1 "*) ok "manifest records rustc" ;; *) bad "manifest records rustc" "$(cat "$m" 2>&1)" ;; esac

# test.sh, mode "command": the configured command, in the configured environment, recorded with the codebase
run st bash "$HERE/test.sh" fixbare main
expect "test.sh refuses a codebase with no test command" 1 "no test command"
run st bash "$HERE/test.sh" fix main
expect "test.sh passes the fixture suite" 0
rec=$(tail -n 1 "$T/ledger.jsonl" 2>/dev/null)
if [ "$(jq -r '[.kind, .codebase, .rev, .mode, .exit_status, .tests_failed, (.tests_passed >= 1), .script_test] | @tsv' <<<"$rec" 2>/dev/null)" \
     = "$(printf 'tests\tfix\t%s\tcommand\t0\t0\ttrue\ttrue' "$sha")" ]; then ok "tests record names the codebase"; else bad "tests record" "$rec"; fi
run st bash "$HERE/test.sh" fix bad
expect "test.sh fails the failing branch" 1
rec=$(tail -n 1 "$T/ledger.jsonl" 2>/dev/null)
[ "$(jq -r '[.exit_status, (.failing_tests | join(","))] | @tsv' <<<"$rec" 2>/dev/null)" = "$(printf '1\ttests::one_is_one')" ] && ok "failing test is named in the record" || bad "failing record" "$rec"
[ "$(wc -l < "$T/ledger.jsonl")" = 2 ] && ok "one record per test.sh run" || bad "record count" "$(wc -l < "$T/ledger.jsonl")"

# ---- Task 2 review fixes ----
# build.sh never builds from a worktree someone edited
wtfix=$T/wt/${sha:0:12}
echo '// stray edit' >> "$wtfix/benches/wl.rs"
run st bash "$HERE/build.sh" fix main wl
expect "build.sh refuses to reuse a dirty worktree" 1 "has uncommitted changes"
[[ $err == *"benches/wl.rs"* ]] && ok "build.sh names the dirty path" || bad "build.sh names the dirty path" "$err"
git -C "$wtfix" checkout -q -- benches/wl.rs
run st bash "$HERE/build.sh" fix main wl
expect "build.sh reuses a clean worktree" 0
# test.sh keeps every run's logs: a second run of the same commit adds a log, it replaces none
# This is also the staleness check: `bad` was tested after `main`, and with one cargo target dir
# for every worktree cargo handed `main` the `bad` commit's test binary (same artifact name, older
# source files). With a target dir per commit, `main` after `bad` tests `main`.
run st bash "$HERE/test.sh" fix main
expect "test.sh after another commit still tests its own commit" 0
[[ $err == *"cargo target dir $T/target/r3-test-fix/${sha:0:12}"* ]] && ok "test.sh prints its per-commit target dir" || bad "test.sh prints its per-commit target dir" "$err"
n=$(ls "$T/gate" 2>/dev/null | command grep -c "^${sha:0:12}\..*tests\.log$")
[ "$n" = 2 ] && ok "one log per test.sh run of a commit" || bad "one log per test.sh run of a commit" "$n logs: $(ls "$T/gate" 2>&1 | tr '\n' ' ')"
logs=$(tail -n 2 "$T/ledger.jsonl" | jq -r '.steps.tests.log // empty' | sort -u | wc -l)
[ "$(wc -l < "$T/ledger.jsonl")" = 3 ] && [ "$logs" -ge 1 ] && [ -f "$(tail -n 1 "$T/ledger.jsonl" | jq -r .steps.tests.log)" ] && ok "each record names its own log" || bad "each record names its own log" "$(tail -n 1 "$T/ledger.jsonl")"
# the script-test switch may not point into the repository, directly or through a link
(R3_SCRIPT_TEST_DIR=$T r3_script_test) 2>/dev/null; [ $? -eq 0 ] && ok "r3_script_test accepts a temp dir" || bad "r3_script_test accepts a temp dir" "non-zero"
(unset R3_SCRIPT_TEST_DIR; r3_script_test) 2>/dev/null; [ $? -eq 1 ] && ok "r3_script_test unset is 1" || bad "r3_script_test unset is 1" "other"
(R3_SCRIPT_TEST_DIR=$MSX_WORK/no-such-script-test r3_script_test) 2>/dev/null; [ $? -eq 2 ] && ok "r3_script_test refuses a dir under machsmith with 2" || bad "r3_script_test refuses a dir under machsmith with 2" "other"
run env R3_SCRIPT_TEST_DIR="$MSX_WORK/no-such-script-test" R3_BIN="$R3DEV" bash "$HERE/build.sh" fix main wl
expect "build.sh refuses a script-test dir inside machsmith" 1 "R3_SCRIPT_TEST_DIR"
ln -s "$MSX_ROOT/round3" "$T/link"
run env R3_SCRIPT_TEST_DIR="$T/link" R3_BIN="$R3DEV" bash "$HERE/test.sh" fix main
expect "test.sh refuses a script-test dir that resolves inside machsmith" 1 "R3_SCRIPT_TEST_DIR"
[ ! -e "$MSX_WORK/no-such-script-test" ] && [ ! -e "$MSX_ROOT/round3/ledger.jsonl" ] && [ ! -e "$MSX_ROOT/round3/gate" ] && ok "refused script-test dirs are left untouched" || bad "refused script-test dirs are left untouched" "something was created"

# ---- Task 2c: build.sh pins only what the commit builds, once ----
# an ignored file in the worktree (.cargo/config.toml changes a build without showing in plain status)
mkdir -p "$wtfix/.cargo"; echo '[build]' > "$wtfix/.cargo/config.toml"
run st bash "$HERE/build.sh" fix main wl
expect "build.sh refuses an ignored .cargo/config.toml in the worktree" 1 ".cargo/"
rm -rf "$wtfix/.cargo"
# a build that writes into its own worktree: nothing is pinned
git -C "$fx" checkout -q -b gen main
cat > "$fx/build.rs" <<'RS'
fn main() {
    let d = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    std::fs::write(format!("{d}/generated.txt"), "x").unwrap();
}
RS
git -C "$fx" add build.rs && git -C "$fx" -c user.name=t -c user.email=t@example.invalid commit -q -m "a build script that writes into the tree"
git -C "$fx" checkout -q main
gensha=$(git -C "$fx" rev-parse gen)
run st bash "$HERE/build.sh" fix gen wl
expect "build.sh refuses a build that dirtied its worktree" 1 "after the build"
[ ! -e "$T/bins/fix/${gensha:0:12}/wl" ] && [ ! -e "$T/bins/fix/${gensha:0:12}/wl.meta.json" ] && ok "no binary and no manifest for a dirtied worktree" || bad "dirtied worktree was pinned" "$(ls "$T/bins/fix/${gensha:0:12}" 2>&1)"
# --locked: a commit whose Cargo.lock does not match its Cargo.toml does not build
git -C "$fx" checkout -q -b nolock main
git -C "$fx" rm -q Cargo.lock && git -C "$fx" -c user.name=t -c user.email=t@example.invalid commit -q -m "no lock file"
git -C "$fx" checkout -q main
run st bash "$HERE/build.sh" fix nolock wl
expect "build.sh builds --locked" 1 "--locked"
# a pinned binary is never replaced by a different one
pin=$T/bins/fix/${sha:0:12}/wl
pin_sha=$(sha256sum "$pin" | cut -d' ' -f1)
run st bash "$HERE/build.sh" fix main wl
expect "build.sh accepts a rebuild with the same sha256" 0
[ "$(sha256sum "$pin" | cut -d' ' -f1)" = "$pin_sha" ] && ok "an identical rebuild leaves the pinned binary as it is" || bad "identical rebuild" "sha changed"
cp "$pin" "$T/pin.bak"; echo tampered >> "$pin"; tampered_sha=$(sha256sum "$pin" | cut -d' ' -f1)
run st bash "$HERE/build.sh" fix main wl
expect "build.sh refuses to overwrite a pinned binary with another sha256" 1 "refusing to overwrite"
[[ $err == *"pinned: $tampered_sha"* ]] && [[ $err == *"built:  $pin_sha"* ]] && ok "both sha256s are printed" || bad "both sha256s are printed" "$err"
[ "$(sha256sum "$pin" | cut -d' ' -f1)" = "$tampered_sha" ] && ok "the pinned file is left alone" || bad "the pinned file is left alone" "overwritten"
cp "$T/pin.bak" "$pin"
# test.sh never tests a worktree whose tracked files were edited
twt=$T/wt/${sha:0:12}-test
echo '// stray edit' >> "$twt/src/lib.rs"
run st bash "$HERE/test.sh" fix main
expect "test.sh refuses a reused worktree with modified tracked files" 1 "modified tracked files"
git -C "$twt" checkout -q -- src/lib.rs
touch "$twt/left-by-a-suite.log"
run st bash "$HERE/test.sh" fix main
expect "test.sh reuses a worktree with only untracked leftovers" 0

# ---- Task 2b: one cargo target dir per codebase and commit ----
git -C "$fx" checkout -q -b nb main
sed -i 's/println!("wl{extra}")/println!("wl2{extra}")/' "$fx/benches/wl.rs"
git -C "$fx" -c user.name=t -c user.email=t@example.invalid commit -q -am "another bench"
git -C "$fx" checkout -q main
nbsha=$(git -C "$fx" rev-parse nb)
run st bash "$HERE/build.sh" fix nb wl
expect "build.sh builds a second commit" 0
[[ $err == *"cargo target dir $T/target/r3-bench-fix/${nbsha:0:12}"* ]] && ok "build.sh prints its per-commit target dir" || bad "build.sh prints its per-commit target dir" "$err"
run st bash "$HERE/build.sh" fix main wl
expect "build.sh rebuilds the older commit after a newer one" 0
[ "$("$T/bins/fix/${sha:0:12}/wl")" = "wl extra" ] && [ "$("$T/bins/fix/${nbsha:0:12}/wl")" = "wl2 extra" ] && ok "each commit's binary is its own (no stale artifact)" || bad "stale artifact" "main: $("$T/bins/fix/${sha:0:12}/wl") nb: $("$T/bins/fix/${nbsha:0:12}/wl")"
[ -d "$T/target/r3-bench-fix/${sha:0:12}" ] && [ -d "$T/target/r3-bench-fix/${nbsha:0:12}" ] && [ -d "$T/target/r3-test-fix/${sha:0:12}" ] && ok "one target dir per codebase and commit" || bad "one target dir per codebase and commit" "$(ls "$T/target" "$T/target"/* 2>&1 | tr '\n' ' ')"
run st env R3_BUILD_MIN_FREE_GIB=999999 bash "$HERE/build.sh" fix main wl
expect "build.sh keeps a free-space check" 1 "GiB available"
# prune-targets.sh removes exactly one such dir
P=$HERE/prune-targets.sh
run st bash "$P" fix "${nbsha:0:12}";                 expect "prune-targets arg count" 2 "usage: prune-targets.sh <codebase> <sha12> <bench|test>"
run st bash "$P" scylla "${nbsha:0:12}" bench;        expect "prune-targets unknown codebase" 2 "unknown codebase"
run st bash "$P" fix ../fixbare bench;                expect "prune-targets refuses a path for a sha" 1 "not 12 lowercase hex digits"
run st bash "$P" fix "${nbsha:0:11}" bench;           expect "prune-targets refuses a short sha" 1 "not 12 lowercase hex digits"
run st bash "$P" fix "${nbsha:0:12}" bins;            expect "prune-targets refuses another kind" 1 "bench or test"
run st bash "$P" fix 000000000000 bench;              expect "prune-targets refuses a missing dir" 1 "does not exist"
ln -s "$T/bins" "$T/target/r3-bench-fix/aaaaaaaaaaaa"
run st bash "$P" fix aaaaaaaaaaaa bench;              expect "prune-targets refuses a symbolic link" 1 "symbolic link"
[ -x "$T/bins/fix/${sha:0:12}/wl" ] && ok "a refused prune deletes nothing" || bad "a refused prune deletes nothing" "bins gone"
run st bash "$P" fix "${nbsha:0:12}" bench;           expect "prune-targets removes one bench target dir" 0
[ ! -e "$T/target/r3-bench-fix/${nbsha:0:12}" ] && [ -d "$T/target/r3-bench-fix/${sha:0:12}" ] && [ -d "$T/target/r3-test-fix/${sha:0:12}" ] && [ -x "$T/bins/fix/${nbsha:0:12}/wl" ] \
    && ok "exactly that dir is gone; its siblings, the test dir and the pinned binary stay" || bad "prune removed the wrong things" "$(ls "$T/target"/* 2>&1 | tr '\n' ' ')"
run st bash "$P" fix "${sha:0:12}" test;              expect "prune-targets removes one test target dir" 0
[ ! -e "$T/target/r3-test-fix/${sha:0:12}" ] && [ -d "$T/target/r3-bench-fix/${sha:0:12}" ] && ok "the test dir is gone, the bench dir stays" || bad "prune test dir" "$(ls "$T/target"/* 2>&1 | tr '\n' ' ')"
run bash "$P" cqlite 000000000000 bench;              expect "prune-targets on the real roots refuses a dir that is not there" 1 "does not exist"

[ "$(sha256sum "$R3_LEDGER" 2>/dev/null || echo absent)" = "$real_ledger_before" ] && ok "real ledger untouched" || bad "real ledger untouched" "changed"
[ "$fails" -eq 0 ] && echo "all passed" || { echo "$fails failed"; exit 1; }
