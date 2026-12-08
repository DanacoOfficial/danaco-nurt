rbash -c 'echo $-; cd /; echo st=$?' 2>&1
rbash -c 'echo hi > f; echo st=$?' 2>&1
rbash -c '/bin/echo hi; echo st=$?' 2>&1
rbash -c 'PATH=/x; echo st=$?' 2>&1
rbash -c 'shopt restricted_shell' 2>&1
bash -r -c 'echo restricted; exec ls' 2>&1
bash --restricted -c 'echo restricted2; set +r' 2>&1
