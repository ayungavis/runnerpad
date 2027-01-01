try {
    $scheduler.GetFolder('\').GetTask($path).State
} catch {
    $notFound = 0x80070002, 0x80070003
    if ($_.Exception.GetBaseException().HResult -notin $notFound) { throw }
    0
}
