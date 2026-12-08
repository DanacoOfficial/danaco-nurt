eval 'x=5; echo $x'
cmd='echo hi'
eval $cmd
printf 'echo sourced $1\nY=1\n' > lib.sh
. ./lib.sh arg
echo $Y
eval 'exit 3'
echo not
