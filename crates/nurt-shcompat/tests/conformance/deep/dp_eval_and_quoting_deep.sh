x='a b'
eval "y=$x" 2>&1; echo "[$y]"
eval "y='$x'"; echo "[$y]"
eval 'echo "$x"'
eval echo '$x'
eval "echo \$((1+2))"
q="it's"; eval "echo '${q//\'/\'\\\'\'}'"
eval 'f() { echo defined_in_eval; }'; f
eval 'a=1; b=2'; echo $a$b
eval ''; echo "rc=$?"
eval 'return 3' 2>&1; echo "rc=$?"
