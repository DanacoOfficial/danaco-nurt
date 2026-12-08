n=$( { echo a; echo b; echo c; } | wc -l | tr -d ' '); echo $n
m=$( (echo x; echo y) | tail -1 ); echo $m
total=0; for v in $(seq 1 5); do total=$((total + v)); done; echo $total
