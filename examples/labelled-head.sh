#!/bin/bash
# Reflex labelled cut: kept lines are exact, dropped lines are counted.
seq 1 100 > /tmp/forkless-demo.txt
echo "--- head -n 3 (expect 1,2,3 + marker) ---"
head -n 3 /tmp/forkless-demo.txt
echo "--- tail -n 2 (expect marker first, then 99,100) ---"
tail -n 2 /tmp/forkless-demo.txt
