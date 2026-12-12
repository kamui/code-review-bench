#!/bin/bash
set -eu
hooks="$PWD/.githooks"
repo=$(mktemp -d)
trap 'rm -rf "$repo"' EXIT
git init -q "$repo"
cd "$repo"
base=$(git write-tree)

expect_refusal() {
    local message
    if message=$("$@" 2>&1); then
        echo "Accepted $path with $*" >&2
        exit 1
    fi
    [[ $message == *"$path"* && $message == *"evidence pack"* ]]
}

for path in bench/runs/test/attempts/att-001/stdout.jsonl \
    bench/regrading/test/evidence.tar.gz \
    docs/research/test/upstream/api.json \
    bench/runs/test/ce-review-artifacts/scratch/file \
    bench/runs/test/ce-review-artifacts/ce-code-review/run/scratch-testing/tree/file
do
    mkdir -p "$(dirname "$path")"
    touch "$path"
    git add "$path"
    next=$(git write-tree)
    expect_refusal "$hooks/pre-commit"
    expect_refusal "$hooks/check-payloads" "$base" "$next"
    base=$next
done

echo update >bench/regrading/test/evidence.tar.gz
touch bench/regrading/test/evidence.json bench/runs/test/ce-review-artifacts/review.json
git add .
"$hooks/check-payloads" "$base" "$(git write-tree)"
