set -e
case x in y) :;; esac
echo "case without match is success"
case x in x) false;; esac
echo "not reached"
