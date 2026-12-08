f() { echo "in f: ${V-unset}"; }
V=1 f
echo "after f: ${V-unset}"
V=2 true; echo "after true: ${V-unset}"
V=3 export W=1; echo "${V-unset} ${W}"
V=4 eval 'echo "eval sees $V"'; echo "${V-unset}"
set -o posix
V=5 f
echo "posix after f: ${V-unset}"
