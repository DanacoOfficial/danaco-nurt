x=1; (x=2; echo in$x); echo out$x
{ x=3; }; echo grp$x
(cd /; pwd); pwd | grep -c '^/'
( exit 2 ); echo $?
