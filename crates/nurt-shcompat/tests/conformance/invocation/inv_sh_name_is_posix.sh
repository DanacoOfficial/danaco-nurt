sh -c 'echo $0'
sh -c 'echo ${BASH_VERSION-nobash}'
sh -c 'echo {a,b}'
sh -c 'echo $((1+2))'
sh -c 'x=(1 2); echo ${x[1]}' 2>/dev/null; echo st=$?
sh -c 'echo $-'
sh -c 'set -o' | head -3
sh -c 'type echo' 2>&1
sh -c 'read -p x y' 2>/dev/null </dev/null; echo st=$?
sh -c 'echo $RANDOM' 2>&1 | head -c 20; echo
sh -c 'f() { echo in; }; f'
sh -c 'echo `echo sub`'
sh -c 'echo ${#}' 
sh -c 'trap "echo bye" EXIT'
