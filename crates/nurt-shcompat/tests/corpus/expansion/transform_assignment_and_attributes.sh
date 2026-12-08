declare -i n=5
declare -r r=1
declare -x e=2
declare -a arr=(1 2)
declare -A map=([k]=v)
echo "${n@a}" "${r@a}" "${e@a}" "${arr@a}" "${map@a}"
echo "${n@A}"
echo "${arr@A}"
echo "${map@A}"
