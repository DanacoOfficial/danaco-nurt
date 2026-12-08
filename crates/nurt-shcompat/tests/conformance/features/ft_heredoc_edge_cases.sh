cat <<EOF
$(echo "sub in here")
`echo backtick`
\$escaped \\ back
EOF
cat <<'EOF'
$no \n expansion
EOF
cat <<E1; cat <<E2
one
E1
two
E2
x=1; cat <<EOF
  indented $x
EOF
cat <<- EOF
	tab
	EOF
