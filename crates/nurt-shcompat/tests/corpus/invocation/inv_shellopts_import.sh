SHELLOPTS=xtrace bash -c 'echo hi' 2>&1
SHELLOPTS=errexit:nounset bash -c 'echo $-; false; echo not'
SHELLOPTS=nosuch bash -c 'echo ok' 2>&1
BASHOPTS=extglob bash -c 'shopt extglob'
bash -c 'echo $SHELLOPTS; echo $BASHOPTS'
bash -ex -c 'echo $SHELLOPTS' 2>/dev/null
