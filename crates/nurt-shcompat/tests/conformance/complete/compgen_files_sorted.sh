touch ax ay bz .h1 .h2 v1
mkdir dd .hd sub
touch sub/.x sub/y
echo A; compgen -f | sort
echo B; compgen -f -- . | sort
echo C; compgen -f -- sub/ | sort
echo D; compgen -d | sort
echo E; compgen -d -- . | sort
echo F; compgen -f -- ./ | sort
echo G; compgen -f -- sub/. | sort
echo H; compgen -f -- a | sort
echo I; compgen -f -- nosuch; echo st=$?
echo J; compgen -A file -- s | sort
echo K; compgen -A directory -- ./ | sort
