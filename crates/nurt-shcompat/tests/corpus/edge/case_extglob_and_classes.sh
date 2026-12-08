shopt -s extglob
case ab in +([a-z])) echo 1;; esac; case 5 in +([[:digit:]])) echo 2;; esac
