declare -n a=b; declare -n b=c; c=end; echo "$a"
declare -n x=x 2>&1; echo "rc=$?"
