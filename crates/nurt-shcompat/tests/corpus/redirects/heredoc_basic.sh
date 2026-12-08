cat <<EOF
line one
line two
EOF
cat <<EOF
$((1+2)) $(echo cmd) ${HOME:+home} \$escaped \\ back
EOF
