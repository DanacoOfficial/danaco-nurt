trap 'echo h' HUP; trap 'echo i' 2; trap -p | sort
