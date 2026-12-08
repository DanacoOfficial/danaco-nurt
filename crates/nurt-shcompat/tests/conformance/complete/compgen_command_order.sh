mkdir bin
printf '#!/bin/sh\n' > bin/zcmd
chmod +x bin/zcmd
PATH="$PWD/bin"
alias zalias=ls
zfunc() { :; }
compgen -c -- z
