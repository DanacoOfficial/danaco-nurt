touch f; [ -e f ] && echo e; [ -f f ] && echo f; [ ! -d f ] && echo nd; [ -s f ] || echo empty; [ -x f ] || echo nx; [ -O f ] && echo own; [ -G f ] && echo grp
