a=1; unset a; echo "[${a-u}]"; unset -v nonexistent; echo rc=$?
f() { :; }; unset -f f; type f 2>&1 | head -1
