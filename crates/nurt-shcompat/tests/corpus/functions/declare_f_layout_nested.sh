f15() { for i in a b c; do for j in 1 2; do echo $i$j; done; done; }
f16() { { a; b; } | c; (a; b) | c; }
f17() { case x in x) ;; esac; case x in (y) a;; esac; }
f18() { while true; do break; done; for i; do continue; done; }
f19() { coproc cat; echo x | cat; a |& b; }
f20() { while read -r a; do echo "$a"; done < in > out; }
for n in f15 f16 f17 f18 f19 f20; do declare -f $n; echo "-----"; done
