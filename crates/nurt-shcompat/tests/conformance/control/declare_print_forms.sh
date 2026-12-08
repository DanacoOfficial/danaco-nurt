declare v='a b'
declare -p v
w="it's"
declare -p w
x=$'tab\t'
declare -p x
e=
declare -p e
unset u
declare -p u 2>&1
declare -p PATH | cut -c1-20
