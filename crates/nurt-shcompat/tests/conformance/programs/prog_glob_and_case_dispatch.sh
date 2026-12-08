touch a.txt b.md c.sh d
for f in *; do case $f in *.txt) t=text;; *.md) t=markdown;; *.sh) t=script;; *) t=other;; esac; echo "$f -> $t"; done
