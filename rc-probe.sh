cd ~/pens/olympus/product/kryptos || exit 99
echo "--- rc: nonexistent bus ---"
timeout 12 env DBUS_SESSION_BUS_ADDRESS='unix:path=/nonexistent' kryptos get PROBE --no-fuzzy 2>/tmp/e1.txt
echo "rc-nx=$?"
cat /tmp/e1.txt
echo "--- rc: stall default 5s ---"
python3 /tmp/stall-server.py &
sleep 1
timeout 12 env DBUS_SESSION_BUS_ADDRESS='unix:path=/tmp/kryptos-manual-stall.sock' kryptos get PROBE --no-fuzzy 2>/tmp/e2.txt
echo "rc-stall=$?"
cat /tmp/e2.txt
kill %1 2>/dev/null
echo "--- rc: happy collections ---"
timeout 12 kryptos collections >/dev/null 2>&1
echo "rc-ok=$?"
echo "--- bw-status isolated, gate at default 5s ---"
time timeout 20 kryptos --json bw-status
echo "rc-bw=$?"
echo "--- bw-status isolated, gate raised to 30s via env ---"
time timeout 40 env KRYPTOS_DBUS_TIMEOUT_MS=30000 kryptos --json bw-status
echo "rc-bw30=$?"
