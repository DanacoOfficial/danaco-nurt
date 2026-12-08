if [ 1 -eq 1 ]; then echo yes; else echo no; fi
if false; then echo a; elif true; then echo b; fi
case abc in a*) echo glob;; esac
case x in x|y) echo alt;; *) echo other;; esac
for i in 1 2 3; do echo $i; done
i=0
while [ $i -lt 3 ]; do i=$((i+1)); echo w$i; done
until [ $i -le 0 ]; do i=$((i-1)); done
echo $i
for i in a b c; do [ $i = b ] && continue; [ $i = c ] && break; echo $i; done
