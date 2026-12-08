case a in a) echo one;& b) echo two;; c) echo three;; esac
case a in a) echo one;;& a*) echo two;; *) echo three;; esac
case b in a) echo no;;& b) echo yes;; esac
