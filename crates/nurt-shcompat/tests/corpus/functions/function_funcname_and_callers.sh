a() { b; }
b() { c; }
c() { echo "${FUNCNAME[@]}"; echo "${#FUNCNAME[@]}"; }
a
echo "[${FUNCNAME[@]}]"
f() { echo "${FUNCNAME[0]} ${BASH_LINENO[0]} ${BASH_SOURCE[0]##*/}"; }
f
