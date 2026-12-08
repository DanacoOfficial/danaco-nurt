shopt -s nullglob
shopt nullglob
shopt -q nullglob; echo "rc=$?"
shopt -u nullglob
shopt -q nullglob; echo "rc=$?"
shopt -p nullglob
shopt -s extglob nocaseglob
shopt -p extglob nocaseglob
shopt -o errexit
shopt -s -o errexit
shopt -o errexit
