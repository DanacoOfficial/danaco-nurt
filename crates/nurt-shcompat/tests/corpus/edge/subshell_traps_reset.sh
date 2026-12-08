trap 'echo parent' USR1; ( trap; echo "in sub"; trap -p ) | head -3
