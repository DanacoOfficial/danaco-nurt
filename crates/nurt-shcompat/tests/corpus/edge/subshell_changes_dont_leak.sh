( cd /; x=new; unset PATH_UNUSED; set -- a ); echo "$PWD" | wc -c | tr -d ' ' | grep -c . ; echo "${x-unset} $#"
