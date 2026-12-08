unset_x=1
VAR_A=1
VAR_B=2
export VAR_C=3
arr=(a b)
declare -A map=([k]=v)
compgen -v -- VAR_
echo --
compgen -e -- VAR_
echo --
compgen -A arrayvar -- ar
compgen -A arrayvar -- ma
compgen -A variable -- unset_
