f() {
  local OPTIND=1 opt
  while getopts "ab:c" opt; do
    case $opt in
      a) echo "a";;
      b) echo "b=$OPTARG";;
      c) echo "c";;
      \?) echo "invalid";;
    esac
  done
  shift $((OPTIND-1))
  echo "rest: $*"
}
f -a -b val -c rest1 rest2
f -ab val
f -bval
f -- -a
f x -a
