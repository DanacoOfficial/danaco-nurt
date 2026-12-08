x='a b'
eval "y='$x'"
echo "$y"
eval 'echo "$x"'
eval echo \$x
