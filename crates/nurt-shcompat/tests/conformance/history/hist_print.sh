echo one two
history -p '!!' '!echo:s/one/1/' hello
echo st=$?
history -p '!zzz'
echo st=$?
history
