eval 'echo hello'
eval echo a b c
eval 'x=5; echo $x'
echo "$x"
cmd='echo $((1+2))'
eval "$cmd"
eval 'for i in 1 2; do echo $i; done'
eval ''
echo "rc=$?"
