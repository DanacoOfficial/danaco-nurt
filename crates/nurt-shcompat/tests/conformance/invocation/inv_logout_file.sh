printf 'echo logout-ran\n' > .bash_logout
echo -- c-login
bash --login --noprofile -c ':' < /dev/null
echo -- c-login-exit
bash --login --noprofile -c 'exit 3' < /dev/null
echo st=$?
echo -- interactive-login
printf 'exit\n' | bash --login --noprofile -i 2>/dev/null
echo -- interactive-login-eof
printf 'echo hi\n' | bash --login --noprofile -i 2>/dev/null
echo -- interactive-nologin
printf 'exit\n' | bash --noprofile --norc -i 2>/dev/null
echo -- stdin-login
echo ':' | bash --login --noprofile
echo -- trap-order
bash --login --noprofile -c 'trap "echo exit-trap" EXIT; exit' < /dev/null
