nonexistent_cmd_zz 2>/dev/null; echo $?
/bin/sh -c 'exit 7'; echo $?
touch nox; ./nox 2>/dev/null; echo $?
mkdir dd; ./dd 2>/dev/null; echo $?
/nonexistent/dir/cmd 2>/dev/null; echo $?
