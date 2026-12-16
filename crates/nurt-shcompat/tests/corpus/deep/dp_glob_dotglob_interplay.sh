touch .a .b c
echo *
echo .*
echo .[!.]*
shopt -s dotglob; echo *
shopt -s nullglob; echo .z* | wc -c | tr -d ' '
