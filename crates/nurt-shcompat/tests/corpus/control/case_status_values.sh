case a in a) false;; esac; echo $?
case a in a) true;; esac; echo $?
case a in b) true;; esac; echo $?
case a in a) (exit 5);; esac; echo $?
