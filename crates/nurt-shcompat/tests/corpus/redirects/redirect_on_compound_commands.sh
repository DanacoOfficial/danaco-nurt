{ echo a; echo b; } > grp.txt
cat grp.txt
( echo c; echo d ) >> grp.txt
cat grp.txt
if true; then echo e; fi > if.txt
cat if.txt
for i in 1 2; do echo $i; done > for.txt
cat for.txt
while read -r l; do echo "r:$l"; done < for.txt
case x in x) echo case_out;; esac > case.txt
cat case.txt
