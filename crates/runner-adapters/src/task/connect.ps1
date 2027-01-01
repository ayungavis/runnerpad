$ErrorActionPreference = 'Stop'
$scheduler = [Activator]::CreateInstance([Type]::GetTypeFromProgID('Schedule.Service'))
$scheduler.Connect()
$path = 'runnerpad\' + $env:RUNNERPAD_TASK
