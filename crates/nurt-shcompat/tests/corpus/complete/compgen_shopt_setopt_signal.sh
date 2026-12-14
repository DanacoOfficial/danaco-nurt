compgen -A shopt | wc -l | tr -d ' '
compgen -A shopt -- extg
compgen -A shopt | head -3
compgen -A setopt
echo --
compgen -A signal | wc -l | tr -d ' '
compgen -A signal | head -3
compgen -A signal -- SIGH
compgen -A signal -- SIGRTMAX
