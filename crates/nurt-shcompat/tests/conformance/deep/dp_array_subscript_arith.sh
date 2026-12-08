a=(10 20 30 40)
i=1; echo "${a[i]} ${a[i+1]} ${a[$((i+2))]} ${a[-1]}"
a[i+2]=x; echo "${a[@]}"
a[2*1]=y; echo "${a[@]}"
((a[0]++)); echo "${a[0]}"
j=0; a[j++]=A; a[j++]=B; echo "${a[@]} $j"
echo "${a[ 1 ]}"
declare -A m; m[a b]=1; m["c"]=2; echo "${m[a b]} ${m[c]}"
