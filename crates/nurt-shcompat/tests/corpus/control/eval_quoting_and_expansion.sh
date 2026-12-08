v='a b'
eval echo $v
eval echo "$v"
eval 'echo "$v"'
eval "echo \"\$v\""
eval echo '$v'
eval 'echo $(echo nested)'
