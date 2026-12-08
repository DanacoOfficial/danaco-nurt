echo hi | read a; echo "[$a]"
shopt -s lastpipe
echo hi | read b; echo "[$b]"
echo x y | { read p q; echo "$q"; }
