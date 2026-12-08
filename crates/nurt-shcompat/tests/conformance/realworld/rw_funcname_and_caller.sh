a() { b; }
b() { c; }
c() { echo "${FUNCNAME[*]}"; echo "${#FUNCNAME[@]}"; caller 0; caller 1; }
a
