$ErrorActionPreference = 'Stop'
if (-not $env:CI) { throw 'This test changes your PATH for a moment. Only run it on a CI machine.' }

$source = Get-Content -Raw "$PSScriptRoot\..\install.ps1"
$sandbox = Join-Path ([IO.Path]::GetTempPath()) "runnerpad-test-$([guid]::NewGuid())"
$environment = Get-Item HKCU:\Environment
$realPath = $environment.GetValue('Path', '', 'DoNotExpandEnvironmentNames')
$sessionPath = $env:Path
$script:failures = 0

function Get-ItemPropertyValue { $script:processor }

function Invoke-WebRequest([switch]$UseBasicParsing, $Uri, $OutFile) {
    $script:urls += $Uri
    Copy-Item (Join-Path $script:release ($Uri -split '/')[-1]) $OutFile
}

function Publish($build) {
    $name = "runnerpad-$build-pc-windows-msvc.zip"
    $folder = New-Item -ItemType Directory (Join-Path $script:fake $build)
    $code = "class P { static void Main() { System.Console.WriteLine(`"runnerpad 9.9.9 $build`"); } }"
    Set-Content "$folder\program.cs" $code
    $compiler = 'C:\Windows\Microsoft.NET\Framework\v4.0.30319\csc.exe'
    & $compiler /nologo "/out:$folder\runnerpad.exe" "$folder\program.cs"
    Compress-Archive "$folder\runnerpad.exe" "$script:release\$name"
    $hash = (Get-FileHash "$script:release\$name").Hash.ToLower()
    Set-Content "$script:release\$name.sha256" "$hash  $name"
}

function New-Case($name) {
    $script:case = $name
    $script:fake = Join-Path $sandbox ([guid]::NewGuid())
    $script:release = Join-Path $script:fake 'release'
    $script:bin = Join-Path $script:fake 'my tools'
    $script:processor = 'AMD64'
    $script:urls = @()
    New-Item -ItemType Directory $script:release | Out-Null
    Publish 'x86_64'
    Publish 'aarch64'
    $env:RUNNERPAD_INSTALL_DIR = $script:bin
    $env:RUNNERPAD_VERSION = ''
    $env:Path = $sessionPath
    Set-UserPath '%USERPROFILE%\mine;C:\other'
}

function Set-UserPath($value) {
    New-ItemProperty HKCU:\Environment Path -Value $value -PropertyType ExpandString -Force | Out-Null
}

function Get-UserPath {
    (Get-Item HKCU:\Environment).GetValue('Path', '', 'DoNotExpandEnvironmentNames')
}

function Install {
    $script:failed = $false
    try {
        $script:output = (Invoke-Expression $source) -join "`n"
    } catch {
        $script:failed = $true
        $script:output = "$_"
    }
}

function Check($label, $passed) {
    if ($passed) {
        "ok    ${script:case}: $label"
    } else {
        "FAIL  ${script:case}: $label`n$script:output"
        $script:failures++
    }
}

function Test-Installed($build) { (& "$script:bin\runnerpad.exe") -eq "runnerpad 9.9.9 $build" }

try {
    New-Case 'x64'
    Install
    Check 'installs the right build' (Test-Installed 'x86_64')
    Check 'reports the version' ($output -like "*Installed runnerpad 9.9.9*$bin*")
    Check 'uses the latest release' ($urls[0] -like '*/releases/latest/download/runnerpad-x86_64-*')
    Check 'adds itself to the PATH and keeps the rest' ((Get-UserPath) -eq "%USERPROFILE%\mine;C:\other;$bin")
    Check 'keeps variables in the PATH working' ((Get-Item HKCU:\Environment).GetValueKind('Path') -eq 'ExpandString')
    Check 'works at once in this terminal' ((Get-Command runnerpad).Source -eq "$bin\runnerpad.exe")
    Check 'leaves no temporary files' ("$((Get-ChildItem -Force $bin).Name)" -eq 'runnerpad.exe')
    Check 'keeps the settings of this terminal' ($ProgressPreference -eq 'Continue')
    Install
    Check 'does not add itself twice' ((Get-UserPath) -eq "%USERPROFILE%\mine;C:\other;$bin")
    Check 'says nothing about the PATH then' ($output -notlike '*PATH*')

    New-Case 'arm64'
    $script:processor = 'ARM64'
    Install
    Check 'installs the right build' (Test-Installed 'aarch64')

    New-Case 'empty PATH'
    Set-UserPath ''
    Install
    Check 'adds only itself' ((Get-UserPath) -eq $bin)

    New-Case 'chosen version'
    $env:RUNNERPAD_VERSION = '1.2.3'
    Install
    Check 'downloads that version' ($urls[0] -like '*/releases/download/v1.2.3/runnerpad-x86_64-*')

    New-Case 'another runnerpad first'
    $env:Path = "$fake\aarch64;$sessionPath"
    Install
    Check 'warns about it' ($output -like "*$fake\aarch64\runnerpad.exe*")

    New-Case 'damaged download'
    New-Item -ItemType Directory $bin | Out-Null
    Set-Content "$bin\runnerpad.exe" 'old'
    Add-Content "$release\runnerpad-x86_64-pc-windows-msvc.zip" 'damaged'
    Install
    Check 'is refused' ($failed -and $output -like '*checksum*')
    Check 'keeps the old program' ((Get-Content "$bin\runnerpad.exe") -eq 'old')

    New-Case 'program in use'
    New-Item -ItemType Directory $bin | Out-Null
    Set-Content "$bin\runnerpad.exe" 'old'
    $inUse = [IO.File]::Open("$bin\runnerpad.exe", 'Open', 'Read', 'None')
    Install
    $inUse.Close()
    Check 'is explained' ($failed -and $output -like '*close runnerpad*')
    Check 'leaves no temporary files' ("$((Get-ChildItem -Force $bin).Name)" -eq 'runnerpad.exe')

    New-Case 'missing release'
    Remove-Item "$release\*"
    Install
    Check 'is explained' ($failed -and $output -like '*could not download*')

    New-Case 'other processors'
    $script:processor = 'x86'
    Install
    Check 'are refused' ($failed -and $output -like '*processor: x86*')
} finally {
    Set-UserPath $realPath
    $env:Path = $sessionPath
    Remove-Item -Recurse -Force $sandbox
}

if ($script:failures) { throw "$script:failures failed" }
'All installer tests passed'
