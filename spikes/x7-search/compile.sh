#!/usr/bin/env bash
# X7's compile cost: cold release builds of the spike with each engine alone, each in a fresh
# target directory, timed and its binary sized, then the crates tantivy adds to the in-house
# build, and those of them central's lockfile doesn't hold at any version already.
#
# Usage: ./compile.sh [ROUNDS], three cold builds of each engine by default.
#
# The in-house build is the shared code alone (analyzer, documents, grep, the CLI); the tantivy
# build is that and tantivy, so their difference is what tantivy costs. Neither builds the
# `fetch` feature, whose reef client reef-serve has no need of.
set -euo pipefail
cd "$(dirname "$0")"
# sort and comm agree on order only in one locale
export LC_ALL=C
rounds=${1:-3}

# the disk first, since each cold build takes its own target directory
df -h / | tail -1

# each engine's cold builds in turn, timed, its binary sized, then its target directory removed
declare -A features=([inhouse]="" [tantivy]="--features tantivy")
for round in $(seq "$rounds"); do
  for engine in inhouse tantivy; do
    dir="target/cold-$engine"
    rm -rf "$dir"
    start=$(date +%s.%N)
    # shellcheck disable=SC2086
    CARGO_TARGET_DIR="$dir" cargo build --release --quiet --no-default-features ${features[$engine]}
    end=$(date +%s.%N)
    size=$(stat -c %s "$dir/release/x7-search")
    printf 'round %s, %s: %.1f s, %.2f MiB\n' "$round" "$engine" "$(echo "$end - $start" | bc -l)" \
      "$(echo "$size / 1048576" | bc -l)"
    rm -rf "$dir"
  done
done

# every package a build compiles, by name and version, path packages left out
packages() {
  cargo tree --edges normal,build --prefix none --format '{p}' --no-default-features "$@" \
    | grep -v '(/' | sed 's/ (\*)$//; s/ (proc-macro)$//' | sort -u
}
adds=$(comm -13 <(packages) <(packages --features tantivy))
echo "tantivy adds $(echo "$adds" | wc -l) packages to the in-house build:"
echo "$adds" | tr '\n' ' '
echo

# those whose name central's lockfile doesn't hold at any version
held=$(grep '^name = ' ../../central/Cargo.lock | sed 's/^name = "\(.*\)"$/\1/' | sort -u)
new=$(comm -23 <(echo "$adds" | cut -d' ' -f1 | sort -u) <(echo "$held"))
echo "of which $(echo "$new" | grep -c .) are new to central's lockfile:"
echo "$new" | tr '\n' ' '
echo
