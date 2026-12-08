printf 'echo "$0 ${FUNCNAME[0]-none}"\n' > z.sh
. ./z.sh
f() { . ./z.sh; }
f
