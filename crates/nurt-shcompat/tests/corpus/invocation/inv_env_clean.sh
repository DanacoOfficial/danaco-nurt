env -i /usr/bin/env | wc -l
env -i "$PWD/bin/bash" -c 'echo "[$PATH]"'
env -i "$PWD/bin/bash" -c 'compgen -v | tr "\n" " "'
env -i "$PWD/bin/bash" -c 'declare -p | cut -d= -f1 | tr "\n" ";"'
env -i "$PWD/bin/bash" -c 'export -p'
env -i "$PWD/bin/sh" -c 'echo "[$PATH]"'
env -i HOME=/h "$PWD/bin/bash" -c 'echo ~; echo $HOME'
env -i "$PWD/bin/bash" -c 'echo ~'
