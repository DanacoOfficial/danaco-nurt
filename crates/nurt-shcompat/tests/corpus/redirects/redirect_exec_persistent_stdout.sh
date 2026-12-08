exec > ex.txt
echo captured
echo more
exec >&2
exec 1>/dev/null
echo dropped
