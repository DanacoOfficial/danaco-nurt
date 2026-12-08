a=(one.txt two.txt three.md)
printf '[%s]\n' "${a[@]%.*}" "${a[@]#*e}"
set -- x.c y.c
printf '[%s]\n' "${@%.c}"
