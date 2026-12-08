echo "$POSIXLY_CORRECT" | wc -c
set -o | grep '^posix'
f() { echo in_f; }
type f | head -1
