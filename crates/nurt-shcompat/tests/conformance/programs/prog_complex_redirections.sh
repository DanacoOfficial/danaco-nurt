exec 3>&1
{ echo out; echo err >&2; } 2>&1 >&3 | sed 's/^/ERR: /'
{ echo out2; echo err2 >&2; } 2>/dev/null
exec 3>&-
