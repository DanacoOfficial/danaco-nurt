exec 3> mv.txt
exec 4>&3-
echo via4 >&4
exec 4>&-
cat mv.txt
echo "3 closed: $(echo x >&3 2>&1 | head -c 0; echo done)"
