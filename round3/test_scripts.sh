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
[ "$(r3_cb_env cqlite)" = "CQLITE_DATASETS_ROOT=/home/dev/projects/cqlite/test-data/datasets" ] && ok "cqlite bench env" || bad "cqlite bench env" "$(r3_cb_env cqlite)"
[ "$(r3_cb arrow-rs .base_commit)" = f90e061326bd821a7af09281d9e92de6f3b603d9 ] && [ -z "$(r3_cb cqlite .base_commit)" ] && ok "base commits" || bad "base commits" "$(r3_cb arrow-rs .base_commit)"

# ---- argument checks (no side effects) ----
run bash "$HERE/build.sh" cqlite HEAD;                 expect "build.sh arg count" 2 "usage: build.sh <codebase> <rev> <bench>"
run bash "$HERE/build.sh" scylla HEAD read;            expect "build.sh unknown codebase" 2 "unknown codebase 'scylla'"
run bash "$HERE/build.sh" arrow-rs HEAD read;          expect "build.sh workload of another codebase" 2 "not a workload of codebase arrow-rs"
run bash "$HERE/profile.sh" cqlite /bin/true read;     expect "profile.sh arg count" 2 "usage: profile.sh <codebase> <bin> <workload> <tag>"
run bash "$HERE/profile.sh" scylla /bin/true read A;   expect "profile.sh unknown codebase" 2 "unknown codebase 'scylla'"
run bash "$HERE/profile.sh" arrow-rs /bin/true read A; expect "profile.sh workload of another codebase" 2 "not a workload of codebase arrow-rs"
run bash "$HERE/test.sh" HEAD;                         expect "test.sh arg count" 2 "usage: test.sh <codebase> <rev>"
run bash "$HERE/test.sh" scylla HEAD;                  expect "test.sh unknown codebase" 2 "unknown codebase 'scylla'"

# ---- test.sh never builds the referee ----
if command grep -nE '^[^#]*(msx_cargo|cargo +build|cargo +b )' "$HERE/test.sh" "$HERE/preflight.sh" "$HERE/profile.sh" | command grep -E 'r3-tool|r3_referee|cargo +build' >"$T/hits"; then
    bad "no script builds the referee" "$(cat "$T/hits")"; else ok "no script builds the referee"; fi
tool_before=$(stat -c %Y "$MSX_WORK/target/r3-tool/debug/r3" 2>/dev/null || echo absent)
run env R3_BIN="$T/no-such-r3" bash "$HERE/test.sh" cqlite HEAD
expect "test.sh fails without the referee binary" 1 "$T/no-such-r3 is missing"
[[ $err == *"never builds"* ]] && ok "test.sh says it never builds it" || bad "test.sh says it never builds it" "$err"
[ "$(stat -c %Y "$MSX_WORK/target/r3-tool/debug/r3" 2>/dev/null || echo absent)" = "$tool_before" ] && ok "work/target/r3-tool untouched" || bad "work/target/r3-tool untouched" "changed"
printf '#!/bin/sh\necho "some other tool" >&2; exit 1\n' > "$T/old-r3"; chmod +x "$T/old-r3"
run env R3_BIN="$T/old-r3" bash "$HERE/test.sh" cqlite HEAD
expect "test.sh checks ledger-append before anything long" 1 "lacks a working ledger-append"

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
printf 'target\nCargo.lock\n' > "$fx/.gitignore"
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
# (the commit tested last is run again: with one cargo target dir for every worktree, cargo can
# reuse the newer commit's test binary for an older checkout, which is not what this test is about)
badsha=$(git -C "$fx" rev-parse bad)
run st bash "$HERE/test.sh" fix bad
expect "test.sh runs the same commit again" 1
n=$(ls "$T/gate" 2>/dev/null | command grep -c "^${badsha:0:12}\..*tests\.log$")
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

[ "$(sha256sum "$R3_LEDGER" 2>/dev/null || echo absent)" = "$real_ledger_before" ] && ok "real ledger untouched" || bad "real ledger untouched" "changed"
[ "$fails" -eq 0 ] && echo "all passed" || { echo "$fails failed"; exit 1; }
