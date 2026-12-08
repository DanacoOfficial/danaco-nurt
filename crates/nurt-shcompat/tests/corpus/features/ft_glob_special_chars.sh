touch 'a[1]' 'b*' 'c?' 'd e' '-dash' '.dot'
echo a\[1\] b\* c\? 
echo [a-b]* | tr ' ' '\n' | sort | tr '\n' ' '; echo
echo \.* | tr ' ' '\n' | sort | tr '\n' ' '; echo
echo ./-* 
echo *"["* 
