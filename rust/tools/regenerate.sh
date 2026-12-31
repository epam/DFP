#!/bin/sh
# Regenerates rust/dfp/src/bid/*.rs (except support.rs) from the Java sources. Needs a JDK 11+.
set -e
cd "$(dirname "$0")/../.."
cp java/dfp/src/main/resources/com/epam/deltix/dfp/*.bin rust/dfp/data/
java -Ddfp.data=rust/dfp/data rust/tools/java2rust/Transpiler.java java/dfp/src/main/java/com/epam/deltix/dfp rust/dfp/src/bid
if command -v rustfmt >/dev/null; then
    rustfmt --edition 2021 rust/dfp/src/bid/mod.rs
fi
