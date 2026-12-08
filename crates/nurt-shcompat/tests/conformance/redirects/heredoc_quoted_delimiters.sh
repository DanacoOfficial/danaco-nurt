x=val
cat <<'EOF'
$x $(echo no) \n
EOF
cat <<"EOF"
$x `echo no`
EOF
cat <<\EOF
$x
EOF
cat <<E"O"F
$x
EOF
