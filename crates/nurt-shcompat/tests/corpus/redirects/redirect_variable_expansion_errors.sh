echo x > $UNSET_VAR_XYZ 2>&1
echo "rc=$?"
set -- a b
echo x > $@ 2>&1
echo "rc=$?"
