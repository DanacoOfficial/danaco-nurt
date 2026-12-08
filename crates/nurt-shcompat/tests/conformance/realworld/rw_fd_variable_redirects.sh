exec {fd}>fdv.txt
echo "fd>=10: $((fd >= 10))"
echo via_var >&$fd
exec {fd}>&-
cat fdv.txt
