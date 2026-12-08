IFS=:
compgen -W 'b:a c'
IFS=$' \t\n'
compgen -W 'b:a c'
