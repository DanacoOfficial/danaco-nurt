alias zz=ls
alias aa=ls
f2() { :; }
f1() { :; }
compgen -a
echo --
compgen -A function
echo --
compgen -k
echo --
compgen -k -- wh
