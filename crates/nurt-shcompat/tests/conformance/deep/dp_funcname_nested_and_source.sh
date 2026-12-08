cat > s.sh <<'EOF'
echo "src: ${FUNCNAME[*]-none} ${BASH_SOURCE[*]##*/}"
g() { echo "g: ${FUNCNAME[*]} ${BASH_SOURCE[*]##*/}"; }
g
EOF
f() { . ./s.sh; }
f
. ./s.sh
