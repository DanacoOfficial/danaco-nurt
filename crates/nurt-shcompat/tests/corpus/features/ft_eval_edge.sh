eval
echo "rc=$?"
eval ''
eval ' '
eval 'echo a; echo b'
eval 'false'; echo "rc=$?"
eval 'echo $1' x y
eval "echo \"\$#\"" 1 2 3
