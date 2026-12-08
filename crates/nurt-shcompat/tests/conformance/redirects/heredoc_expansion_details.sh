a='x y'
cat <<EOF
$a "$a" '$a' ${a// /_} $(echo "$a") `echo $a`
\$a \` \" \\ \z
EOF
