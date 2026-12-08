if cmd=$(echo x) && [ "$cmd" = x ]; then echo and_list; fi
if false || true; then echo or_list; fi
if { true; false; }; then echo yes; else echo no; fi
if ( exit 3 ); then echo yes; else echo "no $?"; fi
