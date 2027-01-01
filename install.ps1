& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    $releases = 'https://github.com/ayungavis/runnerpad/releases'

    function Stop-Install($message) { throw "runnerpad install: $message" }

    if ($env:OS -ne 'Windows_NT') { Stop-Install 'this installer is for Windows; use install.sh' }
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor 'Tls12'

    $system = 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\Environment'
    $processor = Get-ItemPropertyValue $system PROCESSOR_ARCHITECTURE
    $build = switch ($processor) {
        'AMD64' { 'x86_64' }
        'ARM64' { 'aarch64' }
        default { Stop-Install "there is no build for this processor: $processor" }
    }
    $archive = "runnerpad-$build-pc-windows-msvc.zip"
    $source = "$releases/latest/download"
    if ($env:RUNNERPAD_VERSION) { $source = "$releases/download/v$env:RUNNERPAD_VERSION" }
    $bin = "$env:LOCALAPPDATA\Programs\runnerpad"
    if ($env:RUNNERPAD_INSTALL_DIR) { $bin = $env:RUNNERPAD_INSTALL_DIR }
    $bin = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($bin).TrimEnd('\')
    $program = "$bin\runnerpad.exe"

    $temporary = Join-Path ([IO.Path]::GetTempPath()) "runnerpad-$([guid]::NewGuid())"
    New-Item -ItemType Directory $temporary | Out-Null
    try {
        foreach ($file in $archive, "$archive.sha256") {
            try {
                Invoke-WebRequest -UseBasicParsing -Uri "$source/$file" -OutFile "$temporary\$file"
            } catch {
                Stop-Install "could not download $source/$file ($_)"
            }
        }
        $expected = (Get-Content -Raw "$temporary\$archive.sha256").Split(' ')[0]
        if ((Get-FileHash "$temporary\$archive" -Algorithm SHA256).Hash -ne $expected) {
            Stop-Install "the checksum of $archive does not match; try again"
        }
        Expand-Archive "$temporary\$archive" "$temporary\app"
        $version = & "$temporary\app\runnerpad.exe" --version
        if (-not $version) { Stop-Install 'the downloaded program does not run on this machine' }

        New-Item -ItemType Directory -Force $bin | Out-Null
        $new = "$bin\.runnerpad.new.exe"
        try {
            Copy-Item "$temporary\app\runnerpad.exe" $new
            Move-Item -Force $new $program
        } catch {
            Remove-Item -Force $new -ErrorAction SilentlyContinue
            Stop-Install "could not replace $program; close runnerpad and try again ($_)"
        }
    } finally {
        Remove-Item -Recurse -Force $temporary
    }
    "Installed $version in $bin"

    $isListed = { param($paths) ($paths -split ';').TrimEnd('\') -contains $bin }
    $userPath = (Get-Item HKCU:\Environment).GetValue('Path', '', 'DoNotExpandEnvironmentNames')
    if (-not (& $isListed ([Environment]::ExpandEnvironmentVariables($userPath)))) {
        $newPath = (@($userPath.TrimEnd(';'), $bin) | Where-Object { $_ }) -join ';'
        New-ItemProperty HKCU:\Environment Path -Value $newPath -PropertyType ExpandString -Force | Out-Null
        [Environment]::SetEnvironmentVariable('RUNNERPAD_PATH_CHANGED', $null, 'User')
        'Added it to your PATH. It works in this terminal; reopen any other terminals.'
    }
    if (-not (& $isListed $env:Path)) { $env:Path = "$env:Path;$bin" }
    $found = (Get-Command runnerpad -CommandType Application | Select-Object -First 1).Source
    if ($found -ne $program) { "Warning: your PATH finds another runnerpad first: $found" }
}
