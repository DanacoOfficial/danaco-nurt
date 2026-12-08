x=1
( x=2; cd /; echo "in $x $PWD" )
echo "out $x"
{ x=3; }
echo "group $x"
( exit 5 ); echo $?
echo $BASH_SUBSHELL $(echo $BASH_SUBSHELL) $( (echo $BASH_SUBSHELL) )
