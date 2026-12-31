#!/bin/sh
# Compares the Rust port with the Java implementation on freshly generated vectors.
# Usage: run.sh [seed] [rounds]; each round is about 74 vectors. Needs a JDK and cargo.
set -e
cd "$(dirname "$0")/../../.."
seed=${1:-1}
rounds=${2:-20000}
work=$(mktemp -d)
oracle=
trap 'kill $oracle 2>/dev/null || true; rm -rf "$work"' EXIT
javac -nowarn -proc:none -d "$work/classes" java/dfp/src/main/java/com/epam/deltix/dfp/*.java rust/tools/parity/Oracle.java
cp -r java/dfp/src/main/resources/. "$work/classes"
mkfifo "$work/vectors"
java -cp "$work/classes" Oracle "$seed" "$rounds" > "$work/vectors" &
oracle=$!
DFP_PARITY_VECTORS="$work/vectors" cargo test --manifest-path rust/Cargo.toml -p deltix-dfp $CARGO_FLAGS --test java_parity -- --nocapture
# Fails if the Java side stopped early, which would leave the comparison incomplete.
wait $oracle
oracle=
