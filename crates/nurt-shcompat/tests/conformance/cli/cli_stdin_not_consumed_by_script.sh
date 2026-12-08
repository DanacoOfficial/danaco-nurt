cat > inner.sh <<'EOF'
cat
EOF
echo x | bash inner.sh 2>/dev/null || echo "no bash"
read -r l; echo "[$l]"
