echo "$BASH_SOURCE:$LINENO"
f() { echo "${BASH_SOURCE[0]}:$LINENO:${FUNCNAME[0]}"; }
f
echo "${BASH_LINENO[@]}"
