f() { local OPTIND=1 o; while getopts "ab:" o; do echo "$o:$OPTARG"; done; }; f -a -b x; f -b y
