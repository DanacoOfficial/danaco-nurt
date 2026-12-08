mkdir d
echo x > d 2>&1
echo "rc=$?"
cat < d 2>&1
echo "rc=$?"
