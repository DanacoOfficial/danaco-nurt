$x = 'global'
function Show { $x }
function Change { $x = 'local'; $x }
Show
Change
$x
function ChangeScript { $script:x = 'script' }
ChangeScript
$x
