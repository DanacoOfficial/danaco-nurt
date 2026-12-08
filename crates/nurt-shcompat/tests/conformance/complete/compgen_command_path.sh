mkdir bin
printf '#!/bin/sh\n' > bin/mycmd1
printf '#!/bin/sh\n' > bin/mycmd2
printf 'x' > bin/notexec
chmod +x bin/mycmd1 bin/mycmd2
PATH="$PWD/bin"
compgen -c -- myc | sort
compgen -c -- notex
echo st=$?
alias mya=ls
myfn() { :; }
compgen -c -- my | sort
