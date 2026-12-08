countdown() { if [ $1 -gt 0 ]; then echo $1; countdown $(( $1 - 1 )); fi; }
countdown 3
depth() { [ $1 -eq 0 ] && return 0; depth $(($1-1)); }
depth 50; echo $?
