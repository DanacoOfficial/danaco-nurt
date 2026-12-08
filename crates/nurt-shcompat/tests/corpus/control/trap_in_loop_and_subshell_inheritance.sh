trap 'echo handled' USR1
( kill -USR1 $BASHPID; echo sub_after )
trap
