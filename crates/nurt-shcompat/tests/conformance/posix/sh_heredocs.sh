x=val
cat <<EOF
plain $x $((1+1)) $(echo cmd)
EOF
cat <<'EOF'
literal $x
EOF
cat <<-EOF
	tab stripped
EOF
cat <<EOF | tr a-z A-Z
piped
EOF
