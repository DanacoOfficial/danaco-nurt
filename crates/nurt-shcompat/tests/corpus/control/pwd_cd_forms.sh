cd /
pwd
cd /usr
pwd
cd -
pwd
echo "$OLDPWD"
cd /usr/../etc
pwd
pwd -P
mkdir -p d/e
ln -s d lnk
cd lnk/e
pwd
pwd -P
cd -P ..
pwd
