x=5
cat <<EOF
$x ${x:-d} $((x*2)) $(echo cmd) `echo bt`
\$x \\ \` \"quote\"
line with trailing backslash \
continued
EOF
cat <<'EOF'
literal $x \\ \`
EOF
cat <<"EOF"
also literal $x
EOF
cat <<\EOF
backslash-quoted $x
EOF
