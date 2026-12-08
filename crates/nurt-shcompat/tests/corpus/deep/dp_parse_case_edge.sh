case a in a) echo 1;; esac
case a in (a) echo 2;; esac
case a in a|b) echo 3;; esac
case a in
  a) echo 4
  ;;
  b) echo no
esac
case "" in "") echo empty;; esac
case a in a) ;; esac; echo "rc=$?"
case esac in esac) echo kw;; esac
