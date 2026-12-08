cat > r.sh <<'EOF'
echo start
return 4
echo never
EOF
. ./r.sh
echo "rc=$?"
