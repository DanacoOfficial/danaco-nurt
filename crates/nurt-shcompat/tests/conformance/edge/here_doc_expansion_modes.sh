x=1; cat <<A
$x \$x `echo b` $(echo c) $((1+1)) \\ \`
A
