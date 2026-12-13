#!/bin/bash
# timeout kills grandchildren too (Job Object tree), labelled on stderr.
timeout -k 2 1 sleep 30
echo "rc=$? (expect 124 + [forkless timeout: killed ...] on stderr)"
