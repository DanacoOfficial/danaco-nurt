readonly -a ra=(1 2)
ra[0]=9
echo "rc=$? ${ra[*]}"
