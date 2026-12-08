mkdir dd sub
touch ax
compgen -o plusdirs -W ab -- '' | sort
echo --
compgen -o dirnames -W ab -- s | sort
echo --
compgen -o dirnames -W ab -- a | sort
echo --
compgen -o default -W ab -- zzz
echo st=$?
compgen -o bashdefault -W ab -- zzz
echo st=$?
compgen -o filenames -W ab -- a
