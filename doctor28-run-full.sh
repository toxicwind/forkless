#!/bin/sh
export CARGO_BUILD_JOBS=2
cargo test --test doctor_wingnu_cells -- --nocapture > doctor28-green-full.txt 2>&1
echo "rc:$?" >> doctor28-green-full.txt
