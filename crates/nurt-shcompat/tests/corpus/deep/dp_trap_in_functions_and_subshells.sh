trap 'echo parent_trap' USR1
f() { kill -USR1 $$; echo after_in_f; }
f
( kill -USR1 $BASHPID; echo sub_after )
g() { trap 'echo func_trap' USR1; }
g
kill -USR1 $$
