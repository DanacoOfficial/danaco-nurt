f() { echo in f; }
f > /nonexistent/dir/file
echo "rc=$?"
