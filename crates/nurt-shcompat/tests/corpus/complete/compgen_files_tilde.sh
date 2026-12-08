mkdir -p "$HOME/xd"
touch "$HOME/xf"
compgen -d -- '~/' | sort
compgen -f -- '~/x' | sort
