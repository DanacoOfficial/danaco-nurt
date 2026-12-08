f() { local a=1 b=2; local c=$a$b; echo $c; }
f
g() { local -r r=1; echo $r; r=2 2>&1; }
g
h() { local x; x=5; echo $x; }
h; echo "[${x-unset}]"
i() { local -i n=2+3; echo $n; local -a arr=(1 2); echo ${#arr[@]}; }
i
j() { local a; local a; echo ok; }
j
k() { local - ; set -f; echo "k noglob: $-" | grep -c f; }
k; echo "$-" | grep -c f
