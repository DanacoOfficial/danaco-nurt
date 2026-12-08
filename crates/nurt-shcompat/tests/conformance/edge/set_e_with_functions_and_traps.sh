set -e; trap 'echo trap_fired' ERR; f() { false; }; f || echo handled; echo end
