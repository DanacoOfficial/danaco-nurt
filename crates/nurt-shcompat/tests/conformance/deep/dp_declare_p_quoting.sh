a='it'"'"'s "q" $x `y` \ back'; declare -p a
b=$'line1\nline2\ttab'; declare -p b
c=; declare -p c
declare -a d=('x y' "z'w" ''); declare -p d
declare -A e=(['k 1']='v"2' [k2]=$'n\nl'); declare -p e
unset f; declare f; declare -p f
