case apple in apple) echo exact;; esac
case apple in a*) echo glob;; esac
case apple in b*|a*) echo alt;; esac
case apple in banana) echo no;; *) echo default;; esac
case "" in "") echo empty;; esac
case x in y) echo no;; esac; echo "rc=$?"
