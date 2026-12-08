check() { local rc=0; [ -d "$1" ] || rc=$((rc|1)); [ -r "$1" ] || rc=$((rc|2)); [ -w "$1" ] || rc=$((rc|4)); return $rc; }
mkdir ok; check ok; echo "ok: $?"; check missing; echo "missing: $?"
