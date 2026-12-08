cat <<'EOF'
#!/bin/sh
case $1 in a) echo "x";; esac
EOF
cat <<EOF
EOF_not_end
EOF
