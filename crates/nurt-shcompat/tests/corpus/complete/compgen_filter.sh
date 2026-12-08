compgen -X 'a*' -W 'aa ab b'
compgen -X '!a*' -W 'aa ab b'
compgen -W 'ab ac bd' -X '&c' -- a
compgen -W 'ab ac bd' -X '!a?'
compgen -W 'ab ac bd' -X 'a*' -X 'b*'
compgen -W 'ab' -X '\&'
compgen -W 'a&b ab' -X 'a\&b'
