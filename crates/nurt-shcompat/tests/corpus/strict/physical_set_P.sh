mkdir -p d/e
ln -s d/e link
cd link
pwd
set -P
cd /
cd "$OLDPWD" 2>/dev/null
pwd -P | sed 's#.*/##'
