f() { echo "${FUNCNAME[@]}"; echo "${BASH_LINENO[@]}"; echo "${BASH_SOURCE[@]##*/}"; }
g() { f; }
g
echo "${FUNCNAME[@]-none}"
