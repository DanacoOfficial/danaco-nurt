for f in $(false); do echo never; done
echo "rc=$?"
for i in 1 2; do (exit $i); done
echo "rc=$?"
