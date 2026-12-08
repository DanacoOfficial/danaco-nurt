echo "$?" 
false; echo "$?"
set -- a b; echo "$#"
echo "$$" | grep -c '^[0-9][0-9]*$'
sh_name=$0; echo "${sh_name##*/}" | grep -c .
: ; echo "$?"
echo "${PPID:+set}"
