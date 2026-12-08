set -- -z; getopts "a" o 2>/dev/null; echo "[$o]"; getopts ":a" o2 -z; echo "[$o2][$OPTARG]"
