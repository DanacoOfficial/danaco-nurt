sh -c 'exit 3'; echo $?
(exit 4); echo $?
false; echo $?
true; echo $?
nonexistent_cmd_xyz 2>/dev/null; echo $?
echo $?
: ; echo $?
