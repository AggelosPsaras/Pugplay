# Builds PugPlay from the current code, installs it over the installed copy
# and starts it. Playtime, settings and covers stay as they are.
# Plain ASCII only: Windows PowerShell misreads anything else in this file.
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$out = Join-Path $root 'target\release'
$cli = Join-Path $out 'pugplay.exe'
# Before there was an installer, PugPlay ran from the build folder.
$built = Join-Path $out 'pugplay-app.exe'

function Get-Copy($path) {
    Get-Process -Name ([IO.Path]::GetFileNameWithoutExtension($path)) -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -eq $path }
}

function Get-Installed {
    $key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\PugPlay'
    $folder = (Get-ItemProperty $key -ErrorAction SilentlyContinue).InstallLocation
    if ($folder) {
        $app = Join-Path $folder.Trim('"') 'pugplay-app.exe'
        if (Test-Path $app) { return $app }
    }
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

function Assert-NoGame {
    $running = Get-Running
    if (-not $running) { Stop-Update 'Could not check whether a game is running. The installed PugPlay was left as it was.' }
    if ($running -like 'Running: *') {
        Stop-Update "$running. Close it first, so no playtime is lost. The installed PugPlay was left as it was."
    }
}

if (Get-Copy $cli) {
    Stop-Update 'The command-line version is running. Stop it with Ctrl+C in its window, or end pugplay.exe in Task Manager if it runs hidden. Then try again.'
}

if (Get-Copy $built) {
    # Windows can't replace a program while it runs.
    Assert-NoGame
    Write-Host 'Closing PugPlay'
    & $built --quit | Out-Null
    $until = (Get-Date).AddSeconds(30)
    while ((Get-Copy $built) -and (Get-Date) -lt $until) { Start-Sleep -Milliseconds 250 }
    if (Get-Copy $built) {
        Stop-Update "PugPlay didn't close. Choose Quit in its tray menu, then run this again."
    }
}

# An installed copy keeps running, and counting, until the new one is ready.
try {
    Write-Host 'Building the command-line version'
    Invoke-Build $root 'cargo' @('build', '--release')
    Write-Host 'Building the desktop app and its installer'
    $setup = & (Join-Path $root 'installer.ps1') | Select-Object -Last 1
} catch {
    Write-Host "Update failed: $_" -ForegroundColor Red
    $old = Get-Installed
    if ($old) {
        if (-not (Get-Copy $old)) { Start-Process $old }
        Write-Host 'The installed version is still there.'
    }
    exit 1
}

Assert-NoGame
Write-Host 'Installing'
# Silent. It closes a running copy the normal way and points autostart at the installed one.
$code = (Start-Process $setup -ArgumentList '/S' -Wait -PassThru).ExitCode
$app = Get-Installed
if ($app) { Start-Process $app }
if ($code -ne 0 -or -not $app) {
    Write-Host "Update failed: the installer ended with code $code." -ForegroundColor Red
    exit 1
}
Write-Host 'PugPlay is updated and running.' -ForegroundColor Green
