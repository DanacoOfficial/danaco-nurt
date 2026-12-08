trap 'echo got_usr1' USR1
kill -USR1 $$
echo after
trap 'echo got_term' TERM
kill -TERM $$
echo after_term
