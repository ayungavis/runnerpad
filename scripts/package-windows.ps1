$ErrorActionPreference = 'Stop'
$target = (rustc -vV | Select-String '^host: (.*)').Matches.Groups[1].Value
$env:RUSTFLAGS = '-C target-feature=+crt-static'
cargo build --release --locked --target $target
if ($LASTEXITCODE) { exit $LASTEXITCODE }

$program = "target/$target/release/runnerpad.exe"
$content = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes("$PWD/$program"))
if ($content -match 'vcruntime140') { throw "$program needs Microsoft's C++ runtime, which a new PC may not have" }

$name = "runnerpad-$target.zip"
New-Item -ItemType Directory -Force target/package | Out-Null
Compress-Archive -Force $program, LICENSE "target/package/$name"
$hash = (Get-FileHash "target/package/$name").Hash.ToLower()
[IO.File]::WriteAllText("$PWD/target/package/$name.sha256", "$hash  $name`n")
