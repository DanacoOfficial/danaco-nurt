a=(x y z)
declare -A m=([k1]=a [k2]=b)
echo "${!a[@]}"
echo "${!m[@]}" | tr ' ' '\n' | sort | tr '\n' ' '; echo
unset a
a[5]=q a[9]=r
echo "${!a[@]}"
