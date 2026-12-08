printf 'x\ny\n' > hf
history -r hf
history
printf 'z\n' >> hf
history -n hf
history
