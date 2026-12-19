#!/bin/sh
# Linker for round 4 test 2B. Rust 1.97 on x86_64-unknown-linux-gnu links with its bundled rust-lld
# (cc is only the driver), so the shuffle uses lld's syntax: --shuffle-sections=<glob>=<seed>, all
# input sections, seeded by R4_SHUFFLE_SEED. Cargo sees one constant linker path, so changing the
# seed changes no fingerprint: build-layout.sh removes the bench executable to force the relink.
if [ -n "$R4_SHUFFLE_SEED" ]; then
    exec cc "-Wl,--shuffle-sections=*=$R4_SHUFFLE_SEED" "$@"
fi
exec cc "$@"
