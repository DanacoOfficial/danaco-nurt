case x in
  x)
    echo multi
    echo line
    ;;
  (y) echo paren;;
esac
case x in (x) echo leading_paren;; esac
case x in x) ;; esac
case x in x) echo last_no_dsemi
esac
