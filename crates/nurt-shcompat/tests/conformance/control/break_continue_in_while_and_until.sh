i=0
while true; do i=$((i+1)); [ $i -gt 3 ] && break; [ $i = 2 ] && continue; echo $i; done
until false; do break; done; echo ok
i=0
while [ $i -lt 3 ]; do i=$((i+1)); case $i in 2) continue;; esac; echo $i; done
