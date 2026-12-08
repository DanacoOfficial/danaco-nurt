a=1 b=$a c=$b
echo "$a $b $c"
x=1 y=2 env | grep -c '^[xy]=' 
v=outer
v=inner sh -c 'echo $v'
echo $v
f() { echo "in f: $v"; }
v=temp f
echo "after: $v"
