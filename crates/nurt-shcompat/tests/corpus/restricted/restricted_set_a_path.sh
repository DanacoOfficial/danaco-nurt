declare -p PATH SHELL > /dev/null 2>&1
echo status=$?
readonly -p | grep -c ' PATH='
