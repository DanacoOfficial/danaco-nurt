echo "${PWD##*/}" | grep -c .
echo "$OLDPWD" | wc -c | tr -d ' '
echo "$SHLVL"
echo "$HOME" | grep -c .
echo "${UID}" | grep -c '^[0-9]'
echo "${EUID}" | grep -c '^[0-9]'
echo "$HOSTTYPE" | grep -c .
echo "$OSTYPE"
echo "${PIPESTATUS[0]}"
echo "$IFS" | od -An -v -tx1 | tr -d " \n"; echo
echo "$PS4"
echo "${PS1-unset}|${PS2-unset}"
echo "${LINES-u} ${COLUMNS-u}"
