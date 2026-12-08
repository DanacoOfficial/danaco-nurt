f() { echo "$1"; }
compgen -W '$(f one) two'
