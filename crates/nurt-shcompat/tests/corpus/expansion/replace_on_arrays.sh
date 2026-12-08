a=(apple banana cherry)
printf '[%s]\n' "${a[@]/a/A}" "${a[@]//a/A}" "${a[@]/#a/X}" "${a[@]/%y/Y}"
