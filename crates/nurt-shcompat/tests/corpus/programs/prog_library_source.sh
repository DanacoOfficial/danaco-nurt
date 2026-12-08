cat > lib.sh <<'EOF'
LIB_VERSION=2
lib::greet() { local who=${1:-world}; echo "hello, $who (lib v$LIB_VERSION)"; }
lib::sum() { local t=0 n; for n; do ((t+=n)); done; echo $t; }
EOF
source ./lib.sh
lib::greet; lib::greet bash; lib::sum 1 2 3 4
declare -F | grep -c 'lib::'
