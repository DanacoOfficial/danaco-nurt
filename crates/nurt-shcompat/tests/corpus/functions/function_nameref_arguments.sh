inc() { local -n n=$1; (( n++ )); }
v=5
inc v
inc v
echo "$v"
swap() { local -n a=$1 b=$2; local t=$a; a=$b; b=$t; }
x=1 y=2
swap x y
echo "$x $y"
