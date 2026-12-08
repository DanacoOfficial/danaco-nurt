printf 'echo from stdin $0 $1\nexit 3\n' | bash -s a b
echo st=$?
printf 'echo %s\n' one two | bash
printf 'echo one\n' | bash -s -- -x
printf 'echo $#\n' | bash -s -x -- a
