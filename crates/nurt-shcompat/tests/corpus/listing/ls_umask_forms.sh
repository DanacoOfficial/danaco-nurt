umask 022; umask; umask -S; umask -p
umask 0077; umask -p
umask u=rwx,g=rx,o=; umask
umask 999 2>&1; echo "rc=$?"
