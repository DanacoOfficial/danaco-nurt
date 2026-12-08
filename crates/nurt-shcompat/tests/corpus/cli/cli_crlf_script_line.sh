printf 'echo a\r\n' > crlf.sh
. ./crlf.sh 2>&1 | od -c | head -2
