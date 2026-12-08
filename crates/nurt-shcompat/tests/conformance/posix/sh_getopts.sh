while getopts "ab:" o; do
  case $o in
    a) echo "a";;
    b) echo "b=$OPTARG";;
    ?) echo "invalid";;
  esac
done
shift $((OPTIND-1))
echo "rest: $*"
