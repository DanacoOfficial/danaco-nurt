function Use-Trap {
    trap { "trapped: $($_.Exception.Message)"; continue }
    throw 'first'
    'after throw'
}
Use-Trap
