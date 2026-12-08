trap 'echo x' INT
trap - INT
trap '' TERM
kill -TERM $$; echo survived_term
trap -p INT TERM
