echo "$(echo '"quoted"')"
echo "$(echo \")"
echo "$(echo 'a$b')"
x=val
echo "$(echo "$x")" "$(echo '$x')"
echo "`echo "$x"`"
echo "`echo '\$x'`"
