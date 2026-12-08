for n in 1 2 3; do
  if [ $n -eq 1 ]; then echo one
  elif [ $n -eq 2 ]; then echo two
  else echo other
  fi
done
if true && false || true; then echo chain; fi
if ! false; then echo neg; fi
