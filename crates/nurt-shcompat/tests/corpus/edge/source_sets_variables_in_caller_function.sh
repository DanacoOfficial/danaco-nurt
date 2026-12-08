printf 'sv=fromfile\n' > s.sh; f() { . ./s.sh; echo $sv; }; f; echo $sv
