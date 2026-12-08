set -- a b c; shift; echo "$# $@ $0" | sed "s|$0|ZERO|"
