f() { trap 'echo exit_from_f' EXIT; }; f; echo end
