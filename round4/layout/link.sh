#!/bin/sh
# Linker for round 4 test 2B: mold, with the input sections shuffled by R4_SHUFFLE_SEED when set.
# Cargo sees one constant linker path, so changing the seed changes no fingerprint: build-layout.sh
# removes the bench executable to force the relink.
if [ -n "$R4_SHUFFLE_SEED" ]; then
    exec cc -fuse-ld=mold "-Wl,--shuffle-sections=$R4_SHUFFLE_SEED" "$@"
fi
exec cc -fuse-ld=mold "$@"
