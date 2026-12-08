mkdir bin
printf 'echo found in PATH\n' > bin/lib2.sh
PATH=$PWD/bin:$PATH
. lib2.sh
source lib2.sh
