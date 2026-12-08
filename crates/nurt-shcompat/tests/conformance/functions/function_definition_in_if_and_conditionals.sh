if true; then
  f() { echo conditional; }
fi
f
[ -n "$(declare -F f)" ] && echo defined
