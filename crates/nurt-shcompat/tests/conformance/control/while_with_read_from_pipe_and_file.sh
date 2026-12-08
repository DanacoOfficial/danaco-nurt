printf 'a\nb\nc\n' | while read -r l; do echo "got $l"; done
printf 'x y\n' > f.txt
while read -r a b; do echo "$b $a"; done < f.txt
n=0
printf '1\n2\n' | while read -r v; do n=$((n+v)); done
echo "n=$n"
