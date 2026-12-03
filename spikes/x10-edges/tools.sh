#!/usr/bin/env bash
# X10: what rust-analyzer's SCIP index and rustdoc's JSON cost on reef and on shoal
#
# Each workspace is indexed from nothing (a fresh target dir, so build scripts and proc macros
# are built too), then again with nothing changed, then after each of the last five commits by
# first parents, rerunning only the workspaces a commit touched. Every run's wall seconds and peak
# RSS go to work/out/times.txt, a line a run: `<what> <workspace> <commit> <seconds> <kb> <exit>`.
#
# It clones reef and shoal into work/ (never touching the checkouts they come from), links
# glommio beside the shoal clone, and drops shoal's [patch.crates-io] of openraft and
# base2histogram, whose forks aren't on this machine, so crates.io's are used, as reef's central
# workspace already builds shoal-core against them.
set -u

HERE=$(cd "$(dirname "$0")" && pwd)
W=$HERE/work
OUT=$W/out
REEF_SRC=${REEF_SRC:-$HERE/../..}
SHOAL_SRC=${SHOAL_SRC:-$HOME/projects/shoal}
GLOMMIO_SRC=${GLOMMIO_SRC:-$HOME/projects/glommio}
mkdir -p "$OUT"

# the clones, at their sources' HEADs
[ -d "$W/reef" ] || git clone -q "$REEF_SRC" "$W/reef"
[ -d "$W/shoal" ] || git clone -q "$SHOAL_SRC" "$W/shoal"
[ -e "$W/glommio" ] || ln -s "$GLOMMIO_SRC" "$W/glommio"

# shoal's checkout with its fork patches dropped
shoal_at() {
    git -C "$W/shoal" checkout -q -f "$1"
    sed -i '/^\[patch\.crates-io\]/,/^base2histogram = /d' "$W/shoal/Cargo.toml"
}

# one timed run: <what> <workspace> <commit> <command...>
timed() {
    local what=$1 space=$2 commit=$3
    shift 3
    local log="$OUT/$what-$space-$commit.log"
    /usr/bin/time -f '%e %M' -o "$OUT/time.tmp" "$@" > "$log" 2>&1
    local code=$?
    echo "$what $space $commit $(tail -1 "$OUT/time.tmp") $code" >> "$OUT/times.txt"
}

# a workspace's directory, by its name
dir_of() {
    case $1 in
        reef-root) echo "$W/reef" ;;
        reef-central) echo "$W/reef/central" ;;
        shoal) echo "$W/shoal" ;;
    esac
}

# SCIP for a workspace, into its own target dir; a replay's runs keep theirs apart, so the
# indexes at HEAD stay for `x10-edges edges`
scip() {
    local space=$1 commit=$2 what=$3 tag=${4:-}
    timed "$what" "$space" "$commit" env CARGO_TARGET_DIR="$W/target-scip-$tag$space" \
        rust-analyzer scip "$(dir_of "$space")" --output "$OUT/$tag$space.scip"
}

# rustdoc's JSON for a workspace, private items too, into its own target dir
doc() {
    local space=$1 commit=$2 what=$3 tag=${4:-}
    (cd "$(dir_of "$space")" && timed "$what" "$space" "$commit" env \
        RUSTDOCFLAGS="-Z unstable-options --output-format json --document-private-items" \
        CARGO_TARGET_DIR="$W/target-doc-$tag$space" cargo doc --no-deps --workspace)
}

# the workspaces a reef commit touched: the root's crates reach central as path deps
reef_touched() {
    local changed
    changed=$(git -C "$W/reef" diff --name-only "$1" "$2")
    if echo "$changed" | grep -qE '^(crates/|xtask/|Cargo\.(toml|lock)$)'; then
        echo reef-root reef-central
    elif echo "$changed" | grep -qE '^central/'; then
        echo reef-central
    fi
}

# the workspaces a shoal commit touched
shoal_touched() {
    if git -C "$W/shoal" diff --name-only "$1" "$2" | grep -qE '(\.rs|Cargo\.(toml|lock))$'; then
        echo shoal
    fi
}

REEF_HEAD=$(git -C "$W/reef" rev-parse --short=10 HEAD)
SHOAL_HEAD=$(git -C "$W/shoal" rev-parse --short=10 origin/HEAD 2>/dev/null || git -C "$W/shoal" rev-parse --short=10 HEAD)
shoal_at "$SHOAL_HEAD"

# from nothing, then again with nothing changed
rm -rf "$W"/target-scip-* "$W"/target-doc-*
for space in reef-root reef-central shoal; do
    case $space in shoal) head=$SHOAL_HEAD ;; *) head=$REEF_HEAD ;; esac
    scip "$space" "$head" scip-cold
    scip "$space" "$head" scip-warm
    doc "$space" "$head" doc-cold
    doc "$space" "$head" doc-warm
done

# reef's last five commits, then shoal's, from the one before them
replay() {
    local repo=$1
    local commits
    commits=$(git -C "$W/$repo" rev-list --first-parent -n 6 HEAD | tac)
    local prev=""
    for commit in $commits; do
        local short=${commit:0:10}
        if [ "$repo" = shoal ]; then shoal_at "$commit"; else git -C "$W/reef" checkout -q -f "$commit"; fi
        if [ -z "$prev" ]; then
            # the base, built and indexed once, untimed for the replay
            local spaces
            case $repo in shoal) spaces=shoal ;; *) spaces="reef-root reef-central" ;; esac
            for space in $spaces; do
                scip "$space" "$short" scip-base replay-
                doc "$space" "$short" doc-base replay-
            done
        else
            local touched
            case $repo in shoal) touched=$(shoal_touched "$prev" "$commit") ;; *) touched=$(reef_touched "$prev" "$commit") ;; esac
            [ -z "$touched" ] && echo "scip-update none $short 0 0 0" >> "$OUT/times.txt"
            for space in $touched; do
                scip "$space" "$short" scip-update replay-
                doc "$space" "$short" doc-update replay-
            done
        fi
        prev=$commit
    done
}
REEF_BRANCH_HEAD=$(git -C "$W/reef" rev-parse HEAD)
replay reef
git -C "$W/reef" checkout -q -f "$REEF_BRANCH_HEAD"
SHOAL_BRANCH_HEAD=$(git -C "$W/shoal" rev-parse HEAD)
replay shoal
shoal_at "$SHOAL_BRANCH_HEAD"
echo done >> "$OUT/times.txt"
