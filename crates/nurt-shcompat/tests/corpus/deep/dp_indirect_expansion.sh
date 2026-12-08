a=b; b=c; echo "${!a}"
arr=(x y); ref='arr[1]'; echo "${!ref}"
ref2='arr[@]'; echo "${!ref2}"
set -- p q; n=2; echo "${!n}"
x=HOME; echo "${!x}" | grep -c .
declare -n nr=a; echo "$nr" "${!nr}"
echo "${!b-unset}"
