umask 027; umask; umask -S
umask 0; touch u; ls -l u | cut -c1-10
ulimit -S -c 0; ulimit -c
times | wc -l | tr -d ' '
