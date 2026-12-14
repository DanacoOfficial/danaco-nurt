printf 'echo a\r\n' > crlf.sh
. ./crlf.sh 2>&1 | od -An -v -tx1 | tr -d " \n"; echo
