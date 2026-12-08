{ echo a; echo b; } > g.txt
{ read x; read y; echo "$y$x"; } < g.txt
( echo e1; echo e2 >&2 ) > o.txt 2> e.txt
cat o.txt e.txt
echo hi | { cat; echo done; }
