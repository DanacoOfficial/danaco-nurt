mkdir -p bin
echo 'echo found_in_path' > bin/mylib.sh
PATH=$PWD/bin:$PATH
. mylib.sh
