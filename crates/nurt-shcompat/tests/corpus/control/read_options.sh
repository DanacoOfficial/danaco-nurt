printf 'abcdef' | { read -n 3 x; echo "[$x]"; }
printf 'abcdef' | { read -N 4 x; echo "[$x]"; }
printf 'a,b,c' | { read -d , x; echo "[$x]"; }
printf 'line1\nline2\n' | { read -d '' x; echo "[$x]"; }
read -t 0.1 x < /dev/null; echo "rc=$?"
printf 'x\n' | { read -p 'prompt: ' v 2>&1; echo "[$v]"; }
printf 'secret\n' | { read -s v; echo "[$v]"; }
