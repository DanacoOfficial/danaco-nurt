foreach ($v in 'a', 'b', 'z') {
    switch ($v) {
        'a' { 'first' }
        'b' { 'second' }
        default { 'other' }
    }
}
