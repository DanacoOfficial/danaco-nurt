kill -l | tr '\n' ' ' | grep -c SIGHUP; kill -l 1 2 9; kill -l SIGINT; kill -l 130
