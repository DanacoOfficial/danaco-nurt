echo a | cat
echo a | cat | cat | tr a-z A-Z
printf '1\n2\n' | while read -r x; do echo "<$x>"; done | cat
! true | false; echo $?
true | false; echo $?
false | true; echo $?
echo x | { read -r v; echo "got $v"; }
