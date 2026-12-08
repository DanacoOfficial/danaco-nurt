for ((i=0; i<5; i++)); do printf '%s ' $i; done; echo
for ((i=10, j=0; i>j; i-=3, j++)); do printf '%s,%s ' $i $j; done; echo
for ((;;)); do echo once; break; done
for ((i=0; i<3; i++)) { printf '%s' $i; }; echo
i=100; for ((i=0; i<2; i++)); do :; done; echo $i
