declare -i n=0
n[0]=1+1
n[1]=2*3
declare -p n
declare -u u
u[0]=abc
echo "${u[0]}"
declare -r r=(1 2)
r[0]=x 2>&1 | head -1
