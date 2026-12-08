i=0; while [ $i -lt 3 ]; do echo w$i; i=$((i+1)); done
until [ $i -eq 0 ]; do i=$((i-1)); echo u$i; done
for x in a b c; do echo $x; done
for x; do echo "arg $x"; done
set -- p q; for x; do echo "arg $x"; done
for i in 1 2 3; do [ $i = 2 ] && continue; echo $i; done
