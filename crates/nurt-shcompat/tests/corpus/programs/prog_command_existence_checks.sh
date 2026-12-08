for c in echo ls nonexistent_cmd_xyz; do if command -v "$c" > /dev/null 2>&1; then echo "$c: found"; else echo "$c: missing"; fi; done
type -t cd; type -t ls | head -1; type -t if
