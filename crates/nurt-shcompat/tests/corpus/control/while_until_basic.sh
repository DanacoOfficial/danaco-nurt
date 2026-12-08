i=0
while [ $i -lt 3 ]; do echo $i; i=$((i+1)); done
until [ $i -le 0 ]; do echo down $i; i=$((i-1)); done
while false; do echo never; done
until true; do echo never; done
echo done
