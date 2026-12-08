touch a.txt b.txt c.log
GLOBIGNORE='*.log'; echo *
GLOBIGNORE='a*:b*'; echo *
GLOBIGNORE=; echo *
unset GLOBIGNORE; echo *
