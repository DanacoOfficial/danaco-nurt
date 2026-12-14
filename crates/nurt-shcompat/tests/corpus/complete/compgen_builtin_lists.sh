compgen -b | head -5
compgen -b | wc -l | tr -d ' '
compgen -A builtin -- ech
compgen -A enabled | wc -l | tr -d ' '
compgen -A disabled
echo st=$?
enable -n test
compgen -A disabled
compgen -A enabled | wc -l | tr -d ' '
compgen -A helptopic | wc -l | tr -d ' '
compgen -A helptopic | head -4
compgen -A helptopic -- sh
