env -i "$PWD/bin/bash" -c 'ls /' 2>&1 | head -1
env -i "$PWD/bin/bash" -c 'type ls' 2>&1
env -i "$PWD/bin/bash" -c 'echo "$PATH"; hash -t ls 2>&1'
