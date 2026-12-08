a=(1 2 3)
a[1]=x
a+=(4)
a+=([10]=ten)
a[${#a[@]}]=last
declare -p a
b=([2]=c [0]=a [1]=b)
declare -p b
c=(x [5]=y z)
declare -p c
