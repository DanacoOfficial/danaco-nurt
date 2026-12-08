echo() { printf 'my echo: %s\n' "$*"; }
echo hi
builtin echo real
command echo also real
unset -f echo
echo plain
