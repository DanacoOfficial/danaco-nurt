i=0; while ((i<3)); do echo $i; ((i++)); done
while false; do :; done; echo "rc=$?"
until true; do :; done; echo "rc=$?"
n=3; while [ $n -gt 0 ]; do n=$((n-1)); done; echo $n
while read -r a b; do echo "$b $a"; done <<< $'1 2\n3 4'
i=0; while :; do i=$((i+1)); [ $i -ge 3 ] && break; done; echo $i
