echo $(( RANDOM >= 0 && RANDOM < 32768 )) $(( $$ > 0 )) $(( SECONDS >= 0 )) $(( LINENO ))
set -- 4 5
echo $(( $1 + $2 )) $(( $# )) $(( ${#} * 2 ))
(exit 3); echo $(( $? + 1 ))
