f1() { if a; then b; else c; fi; }
f2() { case x in x) ;; y) a; b;; esac; }
f4() { cat <<EOF
x
EOF
echo after; }
f6() { a & b & }
f7() { a; b & }
f8() { if a; then b & fi; }
f9() { echo "a  b" >&2; echo 2>&1; }
f10() ( echo sub )
f11() if a; then b; fi
f12() { echo a; } > file
f14() { echo a \
  b; }
f15() { [[ $a == b* ]]; [[ ! -f x || -d y ]]; [[ ( a == b ) ]]; [[ x =~ ^a ]]; }
f16() { echo ${a[@]} "${b[*]}" $'x\ty'; }
f17() { a=1 b=$a; declare -a arr=(x y); local z; }
for n in f1 f2 f4 f6 f7 f8 f9 f10 f11 f12 f14 f15 f16 f17; do declare -f $n | cat -vet; echo "-----"; done
