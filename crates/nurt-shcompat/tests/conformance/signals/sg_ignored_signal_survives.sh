trap '' USR2
sh -c 'kill -USR2 $$; echo alive'
echo "rc=$?"
