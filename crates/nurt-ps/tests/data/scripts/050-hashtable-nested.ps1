$config = @{ db = @{ host = 'localhost'; port = 5432 }; tags = @('a', 'b') }
$config.db.host
$config.db.port + 1
$config.tags[1]
$config['db']['host'].Length
