if false; then echo x; fi
echo "rc=$?"
if true; then false; fi
echo "rc=$?"
