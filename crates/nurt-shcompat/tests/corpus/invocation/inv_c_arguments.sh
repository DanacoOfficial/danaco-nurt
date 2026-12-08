bash -c 'echo "$0" "$1" "$2" "$#"' name a b
bash -c 'echo "$0" "$#"'
bash -c 'echo "$@"' x 1 2 3
bash -c
echo st=$?
bash -c 'exit 7'; echo st=$?
bash -c 'exit 300'; echo st=$?
{ bash -c 'kill -9 $$'; } 2>/dev/null; echo st=$?
