trap '' USR1
kill -USR1 $$
echo survived
trap - USR1
trap 'echo caught' USR2
kill -USR2 $$
echo end
