cd /
pwd
cd /usr
pwd
cd -
pwd
umask 022
umask
cd /nonexistent_dir_xyz 2>/dev/null; echo "rc=$?"
