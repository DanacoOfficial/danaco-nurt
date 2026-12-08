cd /
pushd /usr >/dev/null
pushd /etc >/dev/null
dirs
dirs -p
popd >/dev/null
pwd
popd >/dev/null
pwd
popd 2>&1 | head -1
