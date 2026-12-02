#!/usr/bin/env bash
# X8's compile cost: cold release builds of the spike, which carries candle, tokenizers, hf-hub
# and model2vec beside X7's in-house BM25, against X7's spike built with the in-house index
# alone, each in a fresh target directory, timed and its binary sized. Then the crates the
# models add to the in-house build, and those of them central's lockfile doesn't hold.
#
# Usage: ./compile.sh [ROUNDS], three cold builds of each by default.
set -euo pipefail
cd "$(dirname "$0")"
# sort and comm agree on order only in one locale
export LC_ALL=C
rounds=${1:-3}

# the disk first, since each cold build takes its own target directory
df -h / | tail -1

# one cold build: a fresh target directory, timed, its binary sized, then removed
# $1: the spike's directory, $2: its binary, $3...: cargo's flags
cold() {
  local dir=$1 bin=$2
  shift 2
  local target
  target="$(pwd)/target/cold-$bin"
  rm -rf "$target"
  local start end size
  start=$(date +%s.%N)
  (cd "$dir" && CARGO_TARGET_DIR="$target" cargo build --release --quiet "$@")
  end=$(date +%s.%N)
  size=$(stat -c %s "$target/release/$bin")
  printf '%s: %.1f s, %.2f MiB\n' "$bin" "$(echo "$end - $start" | bc -l)" \
    "$(echo "$size / 1048576" | bc -l)"
  rm -rf "$target"
}

# each spike's cold builds in turn
for round in $(seq "$rounds"); do
  echo "round $round"
  cold ../x7-search x7-search --no-default-features
  cold . x8-semantic
done

# every package a build compiles, by name and version, path packages left out
# $1: the spike's directory, $2...: cargo's flags
packages() {
  local dir=$1
  shift
  (cd "$dir" && cargo tree --edges normal,build --prefix none --format '{p}' "$@") \
    | grep -v '(/' | sed 's/ (\*)$//; s/ (proc-macro)$//' | sort -u
}
adds=$(comm -13 <(packages ../x7-search --no-default-features) <(packages .))
echo "the models add $(echo "$adds" | wc -l) packages to the in-house build:"
echo "$adds" | tr '\n' ' '
echo

# those whose name central's lockfile doesn't hold at any version
held=$(grep '^name = ' ../../central/Cargo.lock | sed 's/^name = "\(.*\)"$/\1/' | sort -u)
new=$(comm -23 <(echo "$adds" | cut -d' ' -f1 | sort -u) <(echo "$held"))
echo "of which $(echo "$new" | grep -c .) are new to central's lockfile:"
echo "$new" | tr '\n' ' '
echo
