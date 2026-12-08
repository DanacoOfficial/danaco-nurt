x=a
y='a*'
case a in $x) echo var;; esac
case abc in $y) echo unquoted_pattern;; esac
case abc in "$y") echo no;; *) echo quoted_literal;; esac
case $(echo val) in val) echo cmdsub;; esac
case "$x" in a) echo quoted_subject;; esac
case $x$x in aa) echo concat;; esac
