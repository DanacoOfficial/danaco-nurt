case 1 in 1) echo a;& 2) echo b;;& *) echo c;; esac
case x in y) echo no;; *) echo default;; esac
case "" in "") echo empty;; esac
case a in a|b|c) echo multi;; esac
case ab in a?) echo q;; esac
case '*' in \*) echo star;; esac
case 'a b' in a\ b) echo sp;; esac
