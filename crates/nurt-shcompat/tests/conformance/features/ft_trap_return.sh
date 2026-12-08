f() { trap 'echo ret_trap' RETURN; echo body; }
f
g() { echo g_body; }
g
