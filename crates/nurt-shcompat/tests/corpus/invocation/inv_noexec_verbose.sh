bash -n -c 'echo not run'
bash -v -c 'echo run' 2>&1
bash -x -c 'echo run; x=1' 2>&1
bash -c 'set -x; echo a' 2>&1
bash --verbose -c 'echo b' 2>&1
bash --noediting -c 'echo c'
bash --noprofile --norc -c 'echo d'
bash --debug -c 'echo e' 2>&1 | head -3
