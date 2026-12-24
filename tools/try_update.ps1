# Installs the latest release and lets the program just built (dist/) update it, as it does from its
# Settings. For a machine without HUSBB: the release workflow, started by hand.
$ErrorActionPreference = 'Stop'
$installed = "$env:ProgramFiles\HUSBB\HUSBB.exe"
if (Test-Path $installed) { throw "HUSBB is installed here already" }
$work = Join-Path ([IO.Path]::GetTempPath()) "husbb try update"
New-Item -ItemType Directory -Force $work | Out-Null

gh release download --repo bugragungoz/HUSBB --pattern '*-x64.msi' --dir $work --clobber
$old = (Get-ChildItem $work -Filter '*.msi' | Select-Object -First 1).FullName
$p = Start-Process msiexec -ArgumentList '/i', "`"$old`"", '/qn', '/norestart' -Wait -PassThru
if ($p.ExitCode -ne 0) { throw "the release was not installed ($($p.ExitCode))" }
$before = (Get-Item $installed).VersionInfo.ProductVersion

$new = (Get-ChildItem dist -Filter '*.msi').FullName
$helper = Join-Path $work 'HUSBB-update.exe'
Copy-Item (Get-ChildItem dist -Filter '*.exe').FullName $helper
$p = Start-Process $helper -ArgumentList '--apply-update', "`"$new`"", "`"$installed`"" -PassThru
# (it starts the new version and ends, or shows what went wrong and waits)
if (-not $p.WaitForExit(120000)) { Stop-Process $p.Id; throw "the update did not end" }
Start-Sleep 5

$after = (Get-Item $installed).VersionInfo.ProductVersion
$want = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$runs = Get-Process HUSBB -ErrorAction SilentlyContinue
"was $before, is $after, wanted $want; started again: $([bool]$runs)"
$runs | Stop-Process -Force
if (-not "$after".StartsWith($want)) { throw "the update is not there" }
