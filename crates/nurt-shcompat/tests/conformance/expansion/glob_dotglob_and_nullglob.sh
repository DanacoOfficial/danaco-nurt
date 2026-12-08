mkdir g; cd g
touch .a b
shopt -s dotglob
echo *
shopt -u dotglob
shopt -s nullglob
echo nomatch*
printf '[%s]\n' nomatch*
shopt -u nullglob
echo nomatch*
