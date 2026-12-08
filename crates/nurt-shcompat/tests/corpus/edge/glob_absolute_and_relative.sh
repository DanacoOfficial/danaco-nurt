mkdir -p r/s; touch r/s/t; echo r/s/*; echo ./r/s/*; echo $PWD/r/s/* | sed "s|$PWD|PWD|"
