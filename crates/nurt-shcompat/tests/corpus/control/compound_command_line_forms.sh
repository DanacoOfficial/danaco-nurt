if true; then echo one; fi; echo two
for i in 1; do echo $i; done; echo after
while false; do :; done; echo wh
{ echo a; }; echo b
( echo c ); echo d
case x in x) echo e;; esac; echo f
[[ 1 == 1 ]] && echo g
(( 1 )) && echo h
