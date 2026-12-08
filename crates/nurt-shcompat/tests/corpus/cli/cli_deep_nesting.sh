f() { if [ $1 -gt 0 ]; then f $(($1-1)); else echo bottom; fi; }
f 100
x=$(echo $(echo $(echo $(echo deep))))
echo $x
