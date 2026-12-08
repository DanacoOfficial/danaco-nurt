{ echo a; echo b >&2; } 2>&1 | sort
( echo x; echo y ) | tac
if true; then echo in_if; fi > if.out; cat if.out
for i in 1 2; do echo $i; done > loop.out; cat loop.out
while read l; do echo "[$l]"; done < loop.out
case a in a) echo c;; esac | cat
