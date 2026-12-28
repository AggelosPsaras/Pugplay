# Builds PugPlay from the current code and restarts it.
# Plain ASCII only: Windows PowerShell misreads anything else in this file.
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$out = Join-Path $root 'target\release'
$app = Join-Path $out 'pugplay-app.exe'
$cli = Join-Path $out 'pugplay.exe'
$backup = Join-Path $root 'target\before-update'

function Get-Copy($path) {
    Get-Process -Name ([IO.Path]::GetFileNameWithoutExtension($path)) -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -eq $path }
}

# Output goes straight to the window, so build errors can be read in full.
function Invoke-Build($folder, $program, $arguments) {
    Push-Location $folder
    # Tools report progress as errors, which must not end the script.
    $ErrorActionPreference = 'Continue'
    try {
        & $program @arguments | Out-Host
        if ($LASTEXITCODE -ne 0) { throw "'$program $arguments' failed. The error is above." }
    } finally { Pop-Location }
}

function Get-Running {
    if (-not (Test-Path $cli)) { return $null }
    $text = (& $cli running) -join "`n"
    if ($LASTEXITCODE -eq 0 -and $text -match '^(Running: |No game is running)') { return $text }
}

function Stop-Update($message) {
    Write-Host $message -ForegroundColor Yellow
    exit 1
}

if (Get-Copy $cli) {
    Stop-Update 'The command-line version is running. Stop it with Ctrl+C in its window, or end pugplay.exe in Task Manager if it runs hidden. Then try again.'
}

try {
    $running = Get-Running
    if (-not $running) {
        Write-Host 'Building the command-line version first, to check for running games'
        Invoke-Build $root 'cargo' @('build', '--release')
        $running = Get-Running
    }
} catch { Stop-Update "$_ PugPlay was left as it was." }
if (-not $running) { Stop-Update 'Could not check whether a game is running. PugPlay was left as it was.' }
if ($running -like 'Running: *') {
    Stop-Update "$running. Close it first, so no playtime is lost. PugPlay was left as it was."
}

if (Get-Copy $app) {
    Write-Host 'Closing PugPlay'
    & $app --quit | Out-Null
    $until = (Get-Date).AddSeconds(30)
    while ((Get-Copy $app) -and (Get-Date) -lt $until) { Start-Sleep -Milliseconds 250 }
    if (Get-Copy $app) {
        Stop-Update "PugPlay didn't close. Choose Quit in its tray menu, then run this again."
    }
}

$failed = $null
try {
    New-Item -ItemType Directory -Force $backup | Out-Null
    foreach ($f in $app, $cli) { if (Test-Path $f) { Copy-Item $f $backup -Force } }

    Write-Host 'Building the command-line version'
    Invoke-Build $root 'cargo' @('build', '--release')
    Write-Host 'Building the desktop app'
    $web = Join-Path $root 'app'
    if (-not (Test-Path (Join-Path $web 'node_modules'))) { Invoke-Build $web 'npm.cmd' @('install') }
    Invoke-Build $web 'npx.cmd' @('tauri', 'build', '--no-bundle')
} catch {
    $failed = $_
    # Both go back, so they always belong together.
    foreach ($f in $app, $cli) {
        $old = Join-Path $backup (Split-Path $f -Leaf)
        if (Test-Path $old) { Copy-Item $old $f -Force -ErrorAction Continue }
    }
}

if (Test-Path $app) { Start-Process $app }
if ($failed) {
    Write-Host "Update failed: $failed" -ForegroundColor Red
    if (Test-Path $app) { Write-Host 'The old version is running again.' }
    exit 1
}
Write-Host 'PugPlay is updated and running.' -ForegroundColor Green
