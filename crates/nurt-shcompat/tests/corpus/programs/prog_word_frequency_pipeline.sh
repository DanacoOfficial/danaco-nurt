printf 'b a c a b a\n' | tr ' ' '\n' | sort | uniq -c | sort -k1,1nr -k2 | awk '{print $2": "$1}'
