echo a"b"'c'd
echo "a"'b'"c"
echo a\ b
echo \$HOME '$HOME' "\$HOME"
echo {a,b}c
echo $'a\nb' | wc -l | tr -d ' '
echo "$(echo "inner")"
echo `echo ${HOME:+x}`
echo ~root | grep -c root
