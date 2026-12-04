try {
    throw [System.ArgumentException]::new('bad argument')
} catch [System.ArgumentException] {
    $_.Exception.Message
    $_.Exception.GetType().Name
}
