# Builds the Windows installer and shows its size and SHA-256.
# Plain ASCII only: Windows PowerShell misreads anything else in this file.
# -Config: extra Tauri settings, such as another name for a test build.
param([string[]]$Config = @())
$ErrorActionPreference = 'Stop'
$web = Join-Path $PSScriptRoot 'app'

# Programs remember where their source code was. Take this PC's folders out,
# as they contain the user's name.
$cargo = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$files = New-Object -ComObject Scripting.FileSystemObject
$short = $files.GetFolder($cargo).ShortPath
$sep = [string][char]0x1f
$before = $env:CARGO_ENCODED_RUSTFLAGS, $env:CFLAGS, $env:CC_SHELL_ESCAPED_FLAGS
$env:CARGO_ENCODED_RUSTFLAGS = @(
    "--remap-path-prefix=$env:USERPROFILE=home"
    "--remap-path-prefix=$PSScriptRoot=pugplay"
    "--remap-path-prefix=$cargo=cargo"
) -join $sep
# The same for the C code. '/' in the flags, as '\' would need escaping.
$env:CC_SHELL_ESCAPED_FLAGS = '1'
$env:CFLAGS = "'/d1trimfile:$cargo\registry\src\' '/d1trimfile:$short\registry\src\'"

Push-Location $web
try {
    # Tools report progress as errors, which must not end the script.
    $ErrorActionPreference = 'Continue'
    if (-not (Test-Path 'node_modules')) {
        & npm.cmd install | Out-Host
        if ($LASTEXITCODE -ne 0) { throw "'npm install' failed. The error is above." }
    }
    $arguments = @('tauri', 'build', '--bundles', 'nsis')
    foreach ($c in $Config) { $arguments += '--config', $c }
    $started = Get-Date
    & npx.cmd @arguments | Out-Host
    if ($LASTEXITCODE -ne 0) { throw 'Building the installer failed. The error is above.' }
} finally {
    Pop-Location
    $env:CARGO_ENCODED_RUSTFLAGS, $env:CFLAGS, $env:CC_SHELL_ESCAPED_FLAGS = $before
}
$ErrorActionPreference = 'Stop'

$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $PSScriptRoot 'target' }
$setup = Get-ChildItem (Join-Path $target 'release\bundle\nsis') -Filter '*-setup.exe' |
    Where-Object { $_.LastWriteTime -ge $started } | Sort-Object LastWriteTime | Select-Object -Last 1
if (-not $setup) { throw 'The build made no installer.' }

# Nothing personal may be inside. The app is checked too, as the installer is compressed.
$latin = [Text.Encoding]::GetEncoding(28591)
foreach ($file in (Join-Path $target 'release\pugplay-app.exe'), $setup.FullName) {
    $text = $latin.GetString([IO.File]::ReadAllBytes($file))
    foreach ($word in $env:USERPROFILE, $short, $PSScriptRoot, "\Users\$env:USERNAME") {
        $wide = $latin.GetString([Text.Encoding]::Unicode.GetBytes($word))
        foreach ($w in $word, $word.Replace('\', '/'), $wide) {
            if ($text.IndexOf($w, [StringComparison]::OrdinalIgnoreCase) -ge 0) { throw "$file contains the path $word" }
        }
    }
}

Write-Host "Installer: $($setup.FullName)"
Write-Host ('Size:      {0:N2} MB ({1:N0} bytes)' -f ($setup.Length / 1MB), $setup.Length)
Write-Host "SHA-256:   $((Get-FileHash $setup.FullName -Algorithm SHA256).Hash.ToLower())"
$setup.FullName
