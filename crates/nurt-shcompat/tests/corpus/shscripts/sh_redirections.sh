echo one > f; echo two >> f; cat f
cat < f | wc -l | tr -d ' '
echo err >&2 2>/dev/null
{ echo a; echo b; } > g; wc -l < g | tr -d ' '
exec 3>h; echo viafd >&3; exec 3>&-; cat h
echo x > /dev/null; echo $?
cat nonexistent_zz 2>/dev/null; echo $?
