attempt=0 max=5
try() { attempt=$((attempt+1)); (( attempt >= 3 )); }
until try; do echo "attempt $attempt failed"; (( attempt >= max )) && break; done
echo "succeeded after $attempt attempts"
