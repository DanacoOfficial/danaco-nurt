run() { "$@" && echo "ok: $*" || echo "fail($?): $*"; }
run true; run false; run sh -c 'exit 3'; run nonexistent_cmd_zz 2>/dev/null
set -e
( false; echo not_here ) || echo "subshell failed"
f() { return 7; }
f || echo "f returned $?"
