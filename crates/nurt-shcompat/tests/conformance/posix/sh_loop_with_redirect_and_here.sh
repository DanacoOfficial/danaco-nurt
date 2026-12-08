while read a b; do echo "$b $a"; done <<EOF
1 2
3 4
EOF
for i in 1 2; do echo $i; done > out.txt
cat out.txt
