try {
    throw 'boom'
} catch {
    "caught: $($_.Exception.Message)"
}
'continues'
