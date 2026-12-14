pwd; pwd -L; pwd -P
cd /tmp; pwd -P | sed 's#.*/##'
times | wc -l | tr -d ' '
