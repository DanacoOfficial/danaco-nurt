trap 'echo exit1' EXIT
f() { trap 'echo exit_in_f' EXIT; }
f
echo body
exit 4
