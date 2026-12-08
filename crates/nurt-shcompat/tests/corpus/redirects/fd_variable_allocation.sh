exec {fd}> alloc.txt
echo "fd >= 10: $(( fd >= 10 ))"
echo data >&$fd
exec {fd}>&-
cat alloc.txt
exec {in}< alloc.txt
read -r x <&$in
echo "x=$x"
exec {in}<&-
