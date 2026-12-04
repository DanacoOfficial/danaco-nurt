function Fail { throw 'x' }
try { Fail } catch { }
$?
$true
$?
