shopt -s nullglob extglob; shopt -q nullglob && shopt -q extglob && echo both
shopt -u nullglob; shopt -q nullglob; echo $?
