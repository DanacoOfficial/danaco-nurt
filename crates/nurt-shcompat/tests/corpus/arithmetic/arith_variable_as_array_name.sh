a=(5 6)
echo $((a)) $((a[0])) $((a[1]))
unset a
a=7
echo $((a[0])) $((a))
