n=5; f=1
while (( n > 1 )); do (( f *= n-- )); done
echo $f
i=0
until (( i >= 3 )); do echo $i; (( i++ )); done
