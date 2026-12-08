command -v ls >/dev/null && echo has_ls
command -v nonexistent_zzz >/dev/null || echo no
f() { :; }
command -V f
type cd if break
alias hi='echo x'
type hi
command -v hi cd f
