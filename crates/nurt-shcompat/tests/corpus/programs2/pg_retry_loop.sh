attempt=0
until (( attempt >= 3 )) || [ -f ready ]; do attempt=$((attempt+1)); echo "try $attempt"; [ $attempt -eq 2 ] && touch ready; done
echo "done after $attempt"
