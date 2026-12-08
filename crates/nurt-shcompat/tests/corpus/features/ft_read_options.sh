printf 'abc\n' | { read -n1 c; echo "$c"; }
printf 'a b\n' | { read -r -a arr; echo "${#arr[@]}"; }
read -t 0 x < /dev/null; echo "rc=$?"
printf 'x\ny\n' | { read -d '' all; echo "${#all}"; }
echo "p" | { read -p 'prompt> ' v 2>/dev/null; echo "$v"; }
printf 'q\n' | { read -ru0 v; echo "$v"; }
