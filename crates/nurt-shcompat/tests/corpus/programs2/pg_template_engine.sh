declare -A vars=([name]=World [count]=3)
tpl='Hello {{name}}, you have {{count}} items{{missing}}.'
out=$tpl
for k in "${!vars[@]}"; do out=${out//"{{$k}}"/${vars[$k]}}; done
out=${out//\{\{*\}\}/}
echo "$out"
