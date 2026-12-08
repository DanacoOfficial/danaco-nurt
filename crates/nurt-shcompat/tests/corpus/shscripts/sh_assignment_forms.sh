a=1 b=2; echo $a$b
c=$a$b; echo $c
d="x y"; e=$d; echo "$e"
f=; echo "[$f]"
A=1 B=2 env | grep -c '^[AB]='
g=1 echo "[$g]"
echo "[$g]"
