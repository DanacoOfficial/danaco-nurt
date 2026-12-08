trap 'echo got USR1' USR1
trap 'echo got TERM; exit 3' TERM
kill -USR1 $$
echo after_usr1
kill -TERM $$
echo not_reached
