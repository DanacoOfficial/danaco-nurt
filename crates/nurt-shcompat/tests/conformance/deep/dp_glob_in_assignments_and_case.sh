touch f1 f2
v=f*; echo "$v"
a=(f*); echo "${a[@]}"
case f1 in f*) echo case_ok;; esac
for x in f*; do echo $x; done
[[ f1 == f* ]] && echo dbl_ok
echo f? f[12] f[!1]
