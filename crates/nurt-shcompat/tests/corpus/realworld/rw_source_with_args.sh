cat > lib.sh <<'EOF'
echo "args: $# $*"
shared=from_lib
return 3
echo unreachable
EOF
. ./lib.sh a b
echo "rc=$? shared=$shared"
source lib.sh
echo "rc=$?"
