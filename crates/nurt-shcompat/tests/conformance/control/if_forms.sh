if true; then echo a; fi
if false; then echo a; else echo b; fi
if false; then echo a; elif true; then echo c; else echo d; fi
if false; then echo a; elif false; then echo c; else echo d; fi
if true
then echo multi
fi
if ! false; then echo negated; fi
if true; false; then echo last_status_decides; else echo else_branch; fi
