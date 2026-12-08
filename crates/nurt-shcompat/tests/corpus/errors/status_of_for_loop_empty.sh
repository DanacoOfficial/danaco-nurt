for i in; do :; done
echo "rc=$?"
false
for i in a; do (exit 4); done
echo "rc=$?"
