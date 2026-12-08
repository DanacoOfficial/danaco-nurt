s='a b'; arr=(x 'y z')
echo "${s@Q} ${s@E} ${s@P} ${s@A} ${s@a}"
echo "${arr[@]@Q}"
declare -A m=([k]=v); echo "${m[@]@K}" "${arr[@]@A}"
declare -i n=5; echo "${n@a}"
x='it'"'"'s'; echo "${x@Q}"
