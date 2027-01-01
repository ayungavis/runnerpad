$ErrorActionPreference = 'Stop'
$scheduler = [Activator]::CreateInstance([Type]::GetTypeFromProgID('Schedule.Service'))
$scheduler.Connect()
$path = 'runnerpad\' + $env:RUNNERPAD_TASK

function Test-Missing($failure) {
    $failure.Exception.GetBaseException().HResult -in 0x80070002, 0x80070003
}
