echo hello > /dev/stdout
echo err > /dev/stderr 2>&1
cat /dev/fd/0 <<< "from_fd0"
