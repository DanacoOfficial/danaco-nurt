v=$(exit 5); echo $?; v=$(true; exit 6); echo $?
