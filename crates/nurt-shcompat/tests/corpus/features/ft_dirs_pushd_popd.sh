mkdir -p a b
pushd a >/dev/null; pushd ../b >/dev/null
dirs -p | sed "s#$PWD##" | wc -l | tr -d ' '
popd >/dev/null; popd >/dev/null
pwd | grep -c '^/'
popd 2>&1 | head -1
