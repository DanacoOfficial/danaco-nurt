bash -o errexit -c 'echo $-'
bash -o pipefail -c 'false | true; echo $?'
bash +o pipefail -c 'false | true; echo $?'
bash -o nosuch -c : 2>&1; echo st=$?
bash -o posix -c 'echo $-; echo ${POSIXLY_CORRECT-unset}'
bash --posix -c 'echo ${POSIXLY_CORRECT-unset}; set -o | grep posix'
bash -o | head -3
bash +o | head -3
bash -O extglob -c 'shopt extglob'
bash +O extglob -c 'shopt extglob'
bash -O nosuch -c : 2>&1; echo st=$?
bash -Z 2>&1 | head -3
echo st=$?
bash --nosuch 2>&1 | head -3
