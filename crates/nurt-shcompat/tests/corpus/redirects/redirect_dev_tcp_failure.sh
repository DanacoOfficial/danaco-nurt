exec 3<> /dev/tcp/127.0.0.1/1 2>&1
echo "rc=$?"
