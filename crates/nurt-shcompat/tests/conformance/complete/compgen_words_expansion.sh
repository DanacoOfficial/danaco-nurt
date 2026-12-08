V=1
compgen -W '$V $(echo sub) ${V:-d e} $((1+2))'
echo --
compgen -W '"a b" '"'"'c d'"'"' x\ y \$z'
echo --
compgen -W '{x,y,z} ~ ~root'
