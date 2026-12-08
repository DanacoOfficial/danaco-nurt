mkdir -p a/b c; base=$PWD
cd a/b; echo "${PWD#$base}"; cd ../..; echo "${PWD#$base}"
pushd c > /dev/null; pushd ../a > /dev/null; dirs -p | sed "s|$base|B|"; popd > /dev/null; popd > /dev/null; echo "${PWD#$base}"
