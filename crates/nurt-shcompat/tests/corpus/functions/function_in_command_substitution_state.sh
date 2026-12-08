n=0
inc() { n=$((n+1)); echo $n; }
v=$(inc)
echo "$v $n"
inc > /dev/null
echo "$n"
