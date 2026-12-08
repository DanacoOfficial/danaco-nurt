set -e; (false; echo no) || echo handled; v=$(false; echo no); echo "[${v}]"
