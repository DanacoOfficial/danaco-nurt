IFS=$'\n'; set -- $(printf 'a b\nc d\n'); echo $#
IFS=; x="a b"; set -- $x; echo $#
IFS=' '; set -- "" "a" ""; echo $#
IFS=,; x=",a,,b,"; set -- $x; echo $# "$@"
IFS=' ,'; x="a , b"; set -- $x; echo $#
