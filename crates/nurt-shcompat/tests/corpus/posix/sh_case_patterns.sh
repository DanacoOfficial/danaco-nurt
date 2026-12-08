case "a b" in "a b") echo quoted;; esac
case abc in [a-c]*) echo bracket;; esac
case abc in *c) echo suffix;; esac
case "" in "") echo empty;; esac
case x in y) ;; *) echo fallthrough_default;; esac
case a in a) echo one;; a) echo two;; esac
