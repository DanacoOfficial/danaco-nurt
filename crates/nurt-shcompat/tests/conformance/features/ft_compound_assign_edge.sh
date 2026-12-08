a=(1 2 3); a+=(4); a+=5; echo "${a[@]}"
s=abc; s+=def; echo $s
declare -i n=1; n+=2; echo $n
n+=x; echo $n
declare -a arr=([0]=a [2]=c); arr+=(d); echo "${!arr[@]}"
x=(); x[3]=y; echo "${#x[@]} ${!x[@]}"
