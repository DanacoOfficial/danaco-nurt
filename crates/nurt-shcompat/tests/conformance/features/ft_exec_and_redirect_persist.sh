exec 7>keep.txt
echo a >&7
echo b >&7
exec 7>&-
cat keep.txt
exec 2>err.txt
echo to_err >&2
exec 2>&1
cat err.txt
