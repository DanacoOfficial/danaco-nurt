X=1 sh -c 'echo ${X-unset}'
X=1; sh -c 'echo ${X-unset}'
export X; sh -c 'echo ${X-unset}'
env -i /usr/bin/env | wc -l | tr -d ' '
