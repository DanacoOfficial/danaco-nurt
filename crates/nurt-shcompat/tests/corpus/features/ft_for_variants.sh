for i in; do echo no; done; echo "rc=$?"
for i in a b; do :; done; echo "$i"
for ((i=0;i<2;i++)); do echo $i; done; echo "$i"
for ((;;)); do break; done; echo ok
for f in *.nomatch; do echo "$f"; done
for x in "a b" c; do echo "[$x]"; done
set -- 1 2; for x; do echo $x; done
for i in {1..3}; do echo -n $i; done; echo
