printf '#!%s/bin/bash\necho bash $0 $1 ${BASH_VERSION%%.*}\n' "$PWD" > s1
printf '#!%s/bin/sh\necho sh $0 $1 ${BASH_VERSION-nobash}\n' "$PWD" > s2
printf '#!%s/bin/bash -x\necho traced\n' "$PWD" > s3
printf '#!/usr/bin/env bash\necho env bash ${BASH_VERSION%%.*}\n' > s4
chmod +x s1 s2 s3 s4
./s1 a
./s2 b
./s3 2>&1
PATH=$PWD/bin:$PATH ./s4
