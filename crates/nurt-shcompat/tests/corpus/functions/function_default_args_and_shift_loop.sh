f() {
  local opt
  while [ $# -gt 0 ]; do
    case $1 in
      -a) echo "flag a";;
      -b) shift; echo "b=$1";;
      --) shift; break;;
      *) echo "other $1";;
    esac
    shift
  done
  echo "rest: $*"
}
f -a -b val x -- y z
