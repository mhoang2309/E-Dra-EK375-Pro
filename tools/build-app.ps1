# Build the EK375 desktop app: prerequisites, tests, release build, dist\EK375\EK375.exe,
# README.txt and dist\EK375-<version>-win64.zip.
#
#   tools\build-app.ps1               build everything (tests included)
#   tools\build-app.ps1 -SkipTests    build without running the tests
#   tools\build-app.ps1 -Install      build, then install to %LOCALAPPDATA%\Programs\EK375
#                                     and create Start Menu + Desktop shortcuts
#   tools\build-app.ps1 -Uninstall    remove the installed copy and its shortcuts
#   tools\build-app.ps1 -CloseRunning close a running EK375.exe that blocks the build first
#
# Settings in %APPDATA%\ek375 are never touched by the script.

param(
    [switch]$Install,
    [switch]$Uninstall,
    [switch]$SkipTests,
    [switch]$CloseRunning
)

$ErrorActionPreference = 'Stop'

$root       = Split-Path -Parent $PSScriptRoot
$uiManifest = Join-Path $root 'ui\Cargo.toml'
$vendorDir  = Join-Path $root 'E-Dra EK375Pro Driver'
$dist       = Join-Path $root 'dist'
$appDir     = Join-Path $dist 'EK375'
$exeName    = 'EK375.exe'
$appTitle   = 'EK375 Keyboard Manager'
$installDir = Join-Path $env:LOCALAPPDATA 'Programs\EK375'
$startLnk   = Join-Path ([Environment]::GetFolderPath('Programs')) "$appTitle.lnk"
$deskLnk    = Join-Path ([Environment]::GetFolderPath('Desktop')) "$appTitle.lnk"

function Write-Step([string]$text) {
    Write-Host ''
    Write-Host "== $text" -ForegroundColor Cyan
}

function Invoke-Cargo {
    # cargo writes progress to stderr; do not turn that into an error record.
    $prev = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    & cargo @args
    $code = $LASTEXITCODE
    $ErrorActionPreference = $prev
    if ($code -ne 0) { throw "cargo $($args -join ' ') failed (exit $code)" }
}

function Get-AppProcess([string]$dir) {
    # Only a copy started from $dir locks the files this script replaces.
    $full = [IO.Path]::GetFullPath($dir).TrimEnd('\') + '\'
    Get-Process -Name 'EK375' -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -and $_.Path.StartsWith($full, [StringComparison]::OrdinalIgnoreCase) }
}

function Stop-IfRunning([string]$dir) {
    $running = @(Get-AppProcess $dir)
    if ($running.Count -eq 0) { return }
    if ($CloseRunning) {
        foreach ($p in $running) {
            Write-Host "Closing EK375.exe (PID $($p.Id), $($p.Path))"
            # Ask the window to close first so the app can finish what it is sending.
            [void]$p.CloseMainWindow()
            if (-not $p.WaitForExit(5000)) { Stop-Process -Id $p.Id -Force; $p.WaitForExit(5000) | Out-Null }
        }
        return
    }
    $list = ($running | ForEach-Object { "  PID $($_.Id): $($_.Path)" }) -join "`n"
    throw ("EK375.exe is still running from the folder this script replaces:`n$list`n" +
           "Close the app window (or: Stop-Process -Id <PID>), or rerun with -CloseRunning to close it automatically.")
}

function Remove-Shortcuts {
    foreach ($lnk in @($startLnk, $deskLnk)) {
        if (Test-Path $lnk) { Remove-Item $lnk -Force }
    }
}

# ---- Uninstall (does not need a build) -------------------------------------------------------
if ($Uninstall) {
    Stop-IfRunning $installDir
    Remove-Shortcuts
    if (Test-Path $installDir) { Remove-Item $installDir -Recurse -Force }
    Write-Host "Uninstalled from $installDir. Settings in %APPDATA%\ek375 were kept."
    exit 0
}

# ---- Prerequisites ---------------------------------------------------------------------------
Write-Step 'Prerequisites'
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw 'cargo not found. Install Rust (MSVC toolchain) from https://rustup.rs and open a new shell.'
}
Write-Host "cargo: $((Get-Command cargo).Source)"
if (-not (Test-Path (Join-Path $vendorDir 'skins\theme1\keyboard\img_keyboard_k870T.png'))) {
    throw "Vendor folder missing or incomplete: '$vendorDir'. Copy the E-Dra driver folder into the repo root (see README.md section 2)."
}
Write-Host "vendor folder: $vendorDir"
if (-not (Test-Path $uiManifest)) { throw "ui\Cargo.toml not found under $root" }

# The project version is set once, in the root Cargo.toml (ui\build.rs checks ui\Cargo.toml).
$rootManifest = Join-Path $root 'Cargo.toml'
$versionLine = Select-String -Path $rootManifest -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1
if (-not $versionLine) { throw 'Cannot read version from Cargo.toml' }
$version = $versionLine.Matches[0].Groups[1].Value
Write-Host "version: $version"

# ---- Tests -----------------------------------------------------------------------------------
if ($SkipTests) {
    Write-Step 'Tests skipped (-SkipTests)'
} else {
    Write-Step 'Tests: library and CLI'
    Push-Location $root
    try { Invoke-Cargo test --quiet } finally { Pop-Location }

    Write-Step 'Tests: ui'
    Invoke-Cargo test --quiet --manifest-path $uiManifest
}

# ---- Release build ---------------------------------------------------------------------------
Write-Step 'Release build (ui)'
Invoke-Cargo build --release --manifest-path $uiManifest
$built = Join-Path $root 'ui\target\release\ek375-ui.exe'
if (-not (Test-Path $built)) { throw "Build output missing: $built" }

# ---- dist\EK375 ------------------------------------------------------------------------------
Write-Step 'Packaging dist\EK375'
if (Test-Path $appDir) { Stop-IfRunning $appDir; Remove-Item $appDir -Recurse -Force }
New-Item -ItemType Directory -Force -Path $appDir | Out-Null
Copy-Item $built (Join-Path $appDir $exeName)

$readmeTemplate = Join-Path $PSScriptRoot 'README.vi.txt'
$readme = (Get-Content -Raw -Encoding UTF8 $readmeTemplate).Replace('{VERSION}', $version)
# UTF-8 with BOM so Notepad shows the Vietnamese text correctly.
[System.IO.File]::WriteAllText((Join-Path $appDir 'README.txt'), $readme, (New-Object System.Text.UTF8Encoding($true)))

# ---- Zip -------------------------------------------------------------------------------------
Write-Step 'Zip'
$zip = Join-Path $dist "EK375-$version-win64.zip"
if (Test-Path $zip) { Remove-Item $zip -Force }
Compress-Archive -Path $appDir -DestinationPath $zip

Write-Step 'Produced'
Get-ChildItem $appDir, $zip | ForEach-Object {
    $kb = [math]::Round($_.Length / 1KB, 1)
    Write-Host ('{0,-60} {1,10:N1} KB' -f $_.FullName, $kb)
}

# ---- Install ---------------------------------------------------------------------------------
if ($Install) {
    Write-Step 'Install'
    Stop-IfRunning $installDir
    New-Item -ItemType Directory -Force -Path $installDir | Out-Null
    Copy-Item (Join-Path $appDir '*') $installDir -Force
    $shell = New-Object -ComObject WScript.Shell
    foreach ($lnk in @($startLnk, $deskLnk)) {
        $sc = $shell.CreateShortcut($lnk)
        $sc.TargetPath       = Join-Path $installDir $exeName
        $sc.WorkingDirectory = $installDir
        $sc.Description      = $appTitle
        $sc.IconLocation     = (Join-Path $installDir $exeName) + ',0'
        $sc.Save()
        Write-Host "shortcut: $lnk"
    }
    Write-Host "installed: $installDir"
}
