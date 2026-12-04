$ErrorActionPreference = 'Stop'
try {
    Write-Error 'stopped here'
    'not printed'
} catch {
    "caught $($_.Exception.Message)"
}
