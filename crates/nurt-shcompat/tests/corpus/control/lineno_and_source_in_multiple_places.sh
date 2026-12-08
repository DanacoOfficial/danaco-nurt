echo "${BASH_SOURCE[0]##*/} ${BASH_LINENO[0]}"
f() { echo "${BASH_SOURCE[0]##*/} ${BASH_LINENO[0]} ${FUNCNAME[0]}"; }
f
