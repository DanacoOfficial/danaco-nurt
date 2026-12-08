set -euo pipefail
trap 'echo "failed at line $LINENO with status $?" >&2; echo cleanup' ERR
echo start
grep -q nomatch <<< "text" || echo "grep found nothing"
false | true
echo "pipeline ok"
f() { return 3; }
f
echo not reached
