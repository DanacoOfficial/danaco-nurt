( exit 3 ); echo $?
( false; ); echo $?
(( 0 )); echo $?
( : ) && echo ok
result=$( (exit 2); echo $? ); echo "$result"
