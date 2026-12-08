history -a -w
echo st=$?
history -r nosuchfile
echo st=$?
history -w /nonexistent/dir/file
echo st=$?
