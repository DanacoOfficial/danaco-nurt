shopt -s nocasematch
case ABC in abc) echo ci;; esac
shopt -u nocasematch
case ABC in abc) echo no;; *) echo cs;; esac
shopt -s extglob
case abab in +(ab)) echo ext;; esac
case x in !(y)) echo not_y;; esac
