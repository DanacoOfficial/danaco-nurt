x='a*'
case abc in $x) echo unquoted_match;; esac
case abc in "$x") echo quoted_match;; *) echo quoted_nomatch;; esac
case 'a*' in "$x") echo literal_match;; esac
