a=(1 2 3)
echo "pre-${a[@]}-post"
echo "pre-${a[*]}-post"
printf '[%s]\n' "pre-${a[@]}-post"
