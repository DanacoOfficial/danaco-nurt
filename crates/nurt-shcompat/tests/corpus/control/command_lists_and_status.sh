true && echo a || echo b
false && echo a || echo b
true || echo no && echo yes
false || false || echo third
true && false || echo recovered
! true && echo no || echo negated_or
{ false; true; } && echo group_ok
echo a; echo b & wait
