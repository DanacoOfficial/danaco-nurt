set -- p q
cat <<EOF
$# $1 $2 $@ $*
$((2*3)) $0
EOF
