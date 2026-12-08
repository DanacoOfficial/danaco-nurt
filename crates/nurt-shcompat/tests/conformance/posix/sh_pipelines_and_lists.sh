echo a | cat | tr a-z A-Z
true && echo and
false || echo or
! false && echo not
false; echo $?
( echo sub; exit 2 ); echo $?
{ echo grp; }
echo a; echo b
