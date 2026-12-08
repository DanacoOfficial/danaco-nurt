parse() {
  local OPTIND opt flag_v=0 file=
  while getopts "vf:" opt; do case $opt in v) flag_v=1;; f) file=$OPTARG;; *) echo "bad"; return 2;; esac; done
  shift $((OPTIND-1))
  echo "v=$flag_v file=$file rest=$*"
}
parse -v -f x.txt a b
parse -f y c
parse -z 2>/dev/null; echo "rc=$?"
