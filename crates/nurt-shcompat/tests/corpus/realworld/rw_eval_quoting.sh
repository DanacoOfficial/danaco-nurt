v='a b'
eval "set -- $v"; echo $#
eval 'echo "$v"'
cmd='echo $((1+1))'; eval "$cmd"
eval "x=5; y=\$x"; echo $y
eval echo '"a   b"'
