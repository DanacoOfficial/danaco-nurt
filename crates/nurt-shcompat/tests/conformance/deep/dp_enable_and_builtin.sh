enable -n echo
echo hi 2>&1 | head -1
builtin echo viabuiltin
enable echo
echo again
builtin nonexistent_zz 2>&1; echo "rc=$?"
enable -a | grep -c '^enable '
