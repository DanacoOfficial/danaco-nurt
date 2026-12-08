set -a
V1=exported
set +a
V2=not
env | grep -c '^V1='
env | grep -c '^V2='
