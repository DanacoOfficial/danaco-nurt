set -u
usage() { echo "usage error" >&2; exit 2; }
while getopts ":v" opt; do
  case $opt in
    v) echo v;;
    \?) echo "bad option -$OPTARG" >&2; usage;;
  esac
done
echo not reached
