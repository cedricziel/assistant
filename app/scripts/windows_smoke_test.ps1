# Starts the built Windows app and checks what only a real desktop can show:
# a window appears, closing it keeps the app in the tray, and starting the app
# again brings the same window back instead of a second instance.
param(
  [Parameter(Mandatory)][string]$Exe,
  [string]$Screenshot
)

$ErrorActionPreference = 'Stop'

function Wait-Until([string]$What, [scriptblock]$Condition, [int]$Seconds = 30) {
  $deadline = (Get-Date).AddSeconds($Seconds)
  while (-not (& $Condition)) {
    if ((Get-Date) -gt $deadline) { throw "Timed out waiting: $What" }
    Start-Sleep -Milliseconds 250
  }
  Write-Host "ok: $What"
}

# MainWindowHandle is zero while the window is hidden.
function Test-WindowVisible {
  $app.Refresh()
  if ($app.HasExited) { throw "The app exited with code $($app.ExitCode)" }
  $app.MainWindowHandle -ne [IntPtr]::Zero
}

$app = Start-Process -FilePath $Exe -PassThru
$null = $app.Handle # Keeps ExitCode readable after the process is gone.
try {
  Wait-Until 'the window appears' { Test-WindowVisible } 60
  if ($app.MainWindowTitle -ne 'Assistant') {
    throw "Unexpected window title '$($app.MainWindowTitle)'"
  }

  # Startup crashes in plugins surface shortly after the first frame.
  Start-Sleep -Seconds 8
  $null = Test-WindowVisible

  if ($Screenshot) {
    Add-Type -AssemblyName System.Windows.Forms, System.Drawing
    $bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $bitmap = [System.Drawing.Bitmap]::new($bounds.Width, $bounds.Height)
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    $graphics.CopyFromScreen($bounds.Location, [System.Drawing.Point]::Empty, $bounds.Size)
    $bitmap.Save($Screenshot)
  }

  $null = $app.CloseMainWindow()
  Wait-Until 'closing hides the window and keeps the app running' { -not (Test-WindowVisible) }

  $second = Start-Process -FilePath $Exe -PassThru
  $null = $second.Handle
  Wait-Until 'a second launch exits' { $second.HasExited }
  if ($second.ExitCode -ne 0) { throw "The second launch exited with $($second.ExitCode)" }
  Wait-Until 'the second launch brings the window back' { Test-WindowVisible }
} finally {
  if (-not $app.HasExited) { $app.Kill() }
}
