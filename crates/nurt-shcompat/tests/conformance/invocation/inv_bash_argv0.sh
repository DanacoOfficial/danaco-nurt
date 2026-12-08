bash -c 'echo $BASH_ARGV0; BASH_ARGV0=renamed; echo $0' arg0
bash -c 'echo ${BASH_ARGC[@]-} ${#BASH_SOURCE[@]}'
