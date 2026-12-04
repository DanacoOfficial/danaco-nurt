try {
    throw 'details'
} catch {
    $_.GetType().Name
    $_.Exception.GetType().Name
    $_.FullyQualifiedErrorId
}
