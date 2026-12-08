times | wc -l | tr -d ' '
: ignored args
true; echo $?
false; echo $?
umask | grep -c '^0'
umask 077
umask
umask -S
umask 022
