trap 'echo caught' TERM
kill -TERM $$
echo continued
trap '' HUP; kill -HUP $$; echo ignored_hup
