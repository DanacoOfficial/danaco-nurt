printf 'abc\n' | { read; echo "[$REPLY]"; }
printf '  abc  \n' | { read; echo "[$REPLY]"; }
