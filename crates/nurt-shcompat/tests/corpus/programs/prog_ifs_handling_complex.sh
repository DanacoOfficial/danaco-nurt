data="a:b;c d"
IFS=':;' read -ra f <<< "$data"; printf '[%s]' "${f[@]}"; echo
set -- $data; echo $#
IFS=':;'; set -- $data; echo $# "$1" "$2" "$3"; unset IFS
echo "$*"; IFS=, ; echo "$*"; echo "$@"
