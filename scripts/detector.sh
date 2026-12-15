#!/usr/bin/env bash
# detector.sh — forkless anomaly watcher (v1, count-based).
#
# Polls forkless.exe process count via the native pgrep face every
# 2s; alerts loudly (stderr + log file) when count exceeds the
# threshold (default 40 — normal agent shells sit at ~16-25 with
# 5 lanes running). Spin detection needs CPU times the ps face
# does not expose (Toolhelp PID/PPID/COMMAND only); governor-ledger
# based spin detection lands with the ledger-default-on refactor.
#
# Usage: bash scripts/detector.sh [threshold] [interval_s]
# Log: ~/.local/share/forkless/detector.log
set -u
THRESHOLD="${1:-40}"
INTERVAL="${2:-2}"
LOG="${HOME}/.local/share/forkless/detector.log"
mkdir -p "$(dirname "$LOG")"
echo "[detector] watching forkless.exe count (threshold=$THRESHOLD interval=${INTERVAL}s log=$LOG)" >&2
while true; do
  count=$(pgrep forkless 2>/dev/null | wc -l)
  count=$(printf '%s' "$count" | tr -d '[:space:]')
  if [ "${count:-0}" -gt "$THRESHOLD" ] 2>/dev/null; then
    msg="[detector $(date +%H:%M:%S)] ANOMALY forkless.exe count=$count > threshold=$THRESHOLD"
    echo "$msg" >&2
    echo "$msg" >> "$LOG"
  fi
  sleep "$INTERVAL"
done
