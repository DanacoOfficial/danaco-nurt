printf '%(%Y-%m-%d %H:%M:%S)T\n' 0
TZ=UTC printf '%(%Y-%m-%d %H:%M:%S)T\n' 86400
TZ=UTC printf '%(%a %b %e %j)T\n' 1000000000
TZ=UTC printf '%(%s)T\n' 12345
