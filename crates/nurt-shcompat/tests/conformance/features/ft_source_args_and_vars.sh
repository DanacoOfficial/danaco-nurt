cat > a.sh <<'EOF'
echo "n=$# 1=$1 2=$2"
shift
echo "after shift: $#"
EOF
set -- x y z
. ./a.sh p q
echo "outer: $# $1"
