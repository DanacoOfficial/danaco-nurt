touch a.c b.c a.h
GLOBIGNORE='*.h'
echo *
GLOBIGNORE='a*'
echo *
unset GLOBIGNORE
echo *
