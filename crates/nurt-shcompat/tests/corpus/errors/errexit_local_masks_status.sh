set -e
f() { local x=$(false); echo "local masked: $?"; }
f
echo "after"
