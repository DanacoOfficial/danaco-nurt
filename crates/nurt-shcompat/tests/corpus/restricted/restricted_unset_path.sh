unset PATH
echo status=$?
export PATH=/bin
echo status=$?
declare -x PATH=2
echo status=$?
