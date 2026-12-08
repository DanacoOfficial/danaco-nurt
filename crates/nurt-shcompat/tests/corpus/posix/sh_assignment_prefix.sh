A=1 sh -c 'echo $A'
echo "[${A-unset}]"
A=1 B=2 sh -c 'echo $A $B'
f() { echo "in f: $A"; }
A=pre f
echo "[${A-unset}]"
