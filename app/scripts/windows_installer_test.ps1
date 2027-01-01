# Installs the app the way its updater does, over a running copy, then runs the
# smoke test on the installed app and uninstalls it. Changes the installed app
# of the current user, so run it only on a throwaway machine such as CI.
param(
  [Parameter(Mandatory)][string]$Installer,
  [string]$Screenshot
)

$ErrorActionPreference = 'Stop'
$dir = "$env:LOCALAPPDATA\Programs\Assistant"
$exe = "$dir\assistant_app.exe"

# Waits for the process itself: Start-Process -Wait would also wait for the app
# that the installer starts.
function Invoke-Setup([string]$Path) {
  $setup = Start-Process -FilePath $Path -ArgumentList '/SILENT', '/SUPPRESSMSGBOXES' -PassThru
  $null = $setup.Handle
  if (-not $setup.WaitForExit(120000)) { throw "$Path did not finish" }
  if ($setup.ExitCode -ne 0) { throw "$Path exited with $($setup.ExitCode)" }
}

function Get-App {
  for ($i = 0; $i -lt 40; $i++) {
    $app = Get-Process assistant_app -ErrorAction SilentlyContinue
    if ($app) { return $app }
    Start-Sleep -Milliseconds 250
  }
  throw 'The installer did not start the app'
}

Invoke-Setup $Installer
$first = Get-App
Write-Host 'ok: a silent install starts the app'

Start-Sleep -Seconds 5
Invoke-Setup $Installer
$second = Get-App
if (@($second).Count -ne 1 -or $second.Id -eq $first.Id) {
  throw 'The update did not replace the running app'
}
Write-Host 'ok: an update replaces the running app'

$second.Kill()
$second.WaitForExit()
& "$PSScriptRoot\windows_smoke_test.ps1" -Exe $exe -Screenshot $Screenshot

Invoke-Setup "$dir\unins000.exe"
# The uninstaller finishes from a temporary copy of itself.
for ($i = 0; (Test-Path $exe) -and $i -lt 40; $i++) { Start-Sleep -Milliseconds 250 }
if (Test-Path $exe) { throw 'The uninstaller left the app behind' }
Write-Host 'ok: uninstalling removes the app'
