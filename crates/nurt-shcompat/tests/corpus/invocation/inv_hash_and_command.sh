bash -c 'command -v bash; type -t bash; type -P bash' | sed "s|$PWD|PWD|"
bash -c 'help cd | head -1'
