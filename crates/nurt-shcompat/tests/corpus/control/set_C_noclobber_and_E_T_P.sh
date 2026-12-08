set -C; echo "$-" | grep -c C
set +C
set -P
cd /
mkdir -p r/real; ln -s r/real lnk2
cd lnk2; pwd
set +P
