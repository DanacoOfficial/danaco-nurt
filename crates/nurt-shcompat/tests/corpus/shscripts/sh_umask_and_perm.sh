umask 022; umask
umask 077; touch pf; ls -l pf | cut -c1-10
chmod 755 pf; ls -l pf | cut -c1-10
