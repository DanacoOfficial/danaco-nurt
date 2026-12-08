x=val
cat <<EOF
plain $x $((1+1)) $(echo sub)
EOF
cat <<'EOF'
literal $x $(echo no)
EOF
cat <<-EOF
	tab stripped $x
	EOF
cat <<EOF | tr a-z A-Z
piped $x
EOF
