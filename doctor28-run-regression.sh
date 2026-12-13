#!/bin/sh
export CARGO_BUILD_JOBS=2
cargo test --test doctor_shape_matrix -- --nocapture > doctor28-regression.txt 2>&1
echo "shape_rc:$?" >> doctor28-regression.txt
cargo test --lib doctor_help_rc0 -- --nocapture >> doctor28-regression.txt 2>&1
echo "libdoctor_rc:$?" >> doctor28-regression.txt
