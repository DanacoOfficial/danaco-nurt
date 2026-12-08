cd /tmp; cd /; echo "$PWD $OLDPWD"
unset OLDPWD; cd - 2>&1; echo "rc=$?"
