compgen -b | head -5
compgen -b | wc -l
compgen -A builtin -- ech
compgen -A enabled | wc -l
compgen -A disabled
echo st=$?
enable -n test
compgen -A disabled
compgen -A enabled | wc -l
compgen -A helptopic | wc -l
compgen -A helptopic | head -4
compgen -A helptopic -- sh
