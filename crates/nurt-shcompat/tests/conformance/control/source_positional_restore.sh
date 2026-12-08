set -- orig1 orig2
printf 'echo "inside: $*"; shift\n' > p.sh
. ./p.sh
echo "after no args: $*"
. ./p.sh x y z
echo "after with args: $*"
