mkdir -p a/b
cd a; pwd | sed 's#.*/##'
cd b; echo "$OLDPWD" | sed 's#.*/##'
cd - >/dev/null; pwd | sed 's#.*/##'
pushd b >/dev/null; dirs | wc -w | tr -d ' '
popd >/dev/null
cd ..; cd a/../a/b; pwd | sed 's#.*/##'
CDPATH=/; cd tmp 2>&1; echo "rc=$?"
