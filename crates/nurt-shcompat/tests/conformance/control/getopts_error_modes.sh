f() {
  local OPTIND=1 opt
  while getopts ":a:b" opt; do
    case $opt in
      a) echo "a=$OPTARG";;
      b) echo b;;
      :) echo "missing arg for $OPTARG";;
      \?) echo "invalid $OPTARG";;
    esac
  done
}
f -a
f -x
f -b -z -a v
g() { local OPTIND=1 o; while getopts "a:" o; do echo "o=$o"; done; }
g -x 2>&1
g -a 2>&1
