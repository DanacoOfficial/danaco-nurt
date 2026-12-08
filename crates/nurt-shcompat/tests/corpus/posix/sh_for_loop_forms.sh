for i in a b; do echo $i; done
for i; do echo "[$i]"; done
set -- p q
for i; do echo "[$i]"; done
for i in $(seq 1 3); do echo $i; done
