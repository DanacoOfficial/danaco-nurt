case abc in ?bc) echo q;; esac
case abc in [a-c]bc) echo range;; esac
case abc in [!x]bc) echo neg;; esac
case 'a b' in 'a b') echo quoted;; esac
case 'a*' in 'a*') echo literal_star;; esac
case aXb in a[[:upper:]]b) echo class;; esac
case . in .) echo dot;; esac
case /path/to in */to) echo path;; esac
