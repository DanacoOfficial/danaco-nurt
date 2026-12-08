mkdir -p real/sub; ln -s real link
cd link; pwd; pwd -P; echo "$PWD" | sed 's#.*/##'
cd sub; pwd; cd ..; pwd
cd -P . ; pwd | sed 's#.*/##'
cd /; cd "$OLDPWD" >/dev/null; pwd | sed 's#.*/##'
