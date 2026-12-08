printf 'echo "inner ${BASH_SOURCE[0]} ${#BASH_SOURCE[@]}"\n' > inner.sh
printf 'echo "outer ${BASH_SOURCE[0]}"\n. ./inner.sh\n' > outer.sh
. ./outer.sh
echo "main ${BASH_SOURCE[0]##*/}"
