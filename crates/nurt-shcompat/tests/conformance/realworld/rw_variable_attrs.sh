declare -i n=5; n+=3; echo $n; n=2+3; echo $n
declare -u up=abc; echo $up; up=def; echo $up
declare -l low=ABC; echo $low
declare -r ro=1; ro=2 2>/dev/null; echo "rc=$? $ro"
declare -x ex=1; env | grep -c '^ex='
declare -p n up low ro ex 2>&1 | sed 's/^declare //'
readonly -p | grep -c '^declare -r ro'
