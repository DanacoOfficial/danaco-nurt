usage() { echo "usage: $0 [-v] [-n NAME] [-o OUT] files..." >&2; return 2; }
verbose=0; name=; out=
while getopts ":vn:o:h" opt; do
  case $opt in
    v) verbose=$((verbose+1));;
    n) name=$OPTARG;;
    o) out=$OPTARG;;
    h) usage; echo help;;
    :) echo "missing arg for -$OPTARG";;
    \?) echo "unknown -$OPTARG";;
  esac
done
shift $((OPTIND-1))
echo "v=$verbose name=$name out=$out rest=$*"
