<#
.SYNOPSIS
  Build CLI Workspaces for Windows and package it for a release.

.DESCRIPTION
  Run it through build.cmd from the repository root:

    build.cmd dist                a test build: warns about anything not ready to release
    build.cmd dist -Tag v0.3.0    a release build: fails unless the tag is the version in
                                  Cargo.toml, the working tree is clean, and CHANGELOG.md
                                  has a dated "## 0.3.0 (YYYY-MM-DD)" section

  It writes, in dist\:

    cliws-<version>-windows-x64.zip         the portable version: cliws.exe, cliws-app.exe,
                                            README.md, CHANGELOG.md, LICENSE, docs\
    cliws-<version>-windows-x64-setup.exe   the installer, only with -Installer
    cliws-<version>-notes.md                the release notes: this version's CHANGELOG.md
                                            section, how to install, and SHA-256 sums

  The installer (scripts\cliws-setup.iss) is built only by GitHub Actions:
  .github/workflows/release.yml installs Inno Setup on the runner and runs this
  script with -Installer. Inno Setup isn't needed, or looked for, on a dev PC.
  Windows PowerShell 5.1 compatible.
#>
param(
    [string]$Tag = '',
    # Also build the installer with Inno Setup (the release workflow does).
    [switch]$Installer
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

# Any failure: one plain line (an annotation on GitHub) and exit code 1.
trap {
    $message = $_.Exception.Message
    if ($env:GITHUB_ACTIONS -eq 'true') { Write-Host "::error::$message" }
    [Console]::Error.WriteLine("ERROR: $message")
    exit 1
}

$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
$isRelease = $Tag -ne ''
$utf8 = New-Object System.Text.UTF8Encoding $false # no BOM: GitHub would show it

# Release builds stop at the first problem; test builds warn and carry on.
function Write-Problem([string]$Message) {
    if ($isRelease) { throw $Message }
    Write-Warning $Message
}

# Run a program and stop if it fails ($ErrorActionPreference doesn't cover exit codes).
function Invoke-Checked([string]$Program, [string[]]$Arguments) {
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) {
        throw "'$Program $($Arguments -join ' ')' failed with exit code $LASTEXITCODE"
    }
}

# --- What version is this? ---------------------------------------------------

$metadata = (& cargo metadata --no-deps --format-version 1 --locked) | ConvertFrom-Json
if ($LASTEXITCODE -ne 0) { throw 'cargo metadata failed' }
$version = ($metadata.packages | Where-Object { $_.name -eq 'cli-workspaces' }).version
if (-not $version) { throw 'No cli-workspaces package in cargo metadata' }
Write-Host "== CLI Workspaces $version"

if ($isRelease -and $Tag -ne "v$version") {
    throw "Tag '$Tag' doesn't match the version in Cargo.toml ($version): tag v$version, or bump [workspace.package] version"
}

$dirty = & git status --porcelain --untracked-files=no
if ($LASTEXITCODE -ne 0) { Write-Problem 'git status failed: is this a git checkout?' }
elseif ($dirty) { Write-Problem 'Uncommitted changes: the build would be marked -dirty. Commit first.' }

# --- Release notes from CHANGELOG.md ----------------------------------------

$changelog = [System.IO.File]::ReadAllText((Join-Path $root 'CHANGELOG.md'), $utf8)
$lines = $changelog -split "`r?`n"
$heading = '^## ' + [regex]::Escape($version) + '(\s|$)'
$start = -1
for ($i = 0; $i -lt $lines.Count; $i++) {
    if ($lines[$i] -match $heading) { $start = $i; break }
}
$section = @()
if ($start -lt 0) {
    Write-Problem "CHANGELOG.md has no '## $version' section"
} else {
    if ($lines[$start] -notmatch ('^## ' + [regex]::Escape($version) + ' \(\d{4}-\d{2}-\d{2}\)\s*$')) {
        Write-Problem "CHANGELOG.md heading '$($lines[$start])' should be '## $version (YYYY-MM-DD)', dated the day of the release"
    }
    for ($i = $start + 1; $i -lt $lines.Count -and $lines[$i] -notmatch '^## '; $i++) {
        $section += $lines[$i]
    }
}
$body = ($section -join "`n").Trim()
if (-not $body) { $body = "See [CHANGELOG.md](CHANGELOG.md)." }

# --- Build --------------------------------------------------------------------

Write-Host '== cargo build --release (cliws + cliws-app)'
Invoke-Checked 'cargo' @('build', '--release', '--locked', '--workspace')

$cli = Join-Path $root 'target\release\cliws.exe'
$app = Join-Path $root 'target\release\cliws-app.exe'
foreach ($exe in @($cli, $app)) {
    if (-not (Test-Path $exe)) { throw "Missing $exe after the build" }
}

# The exe must say the version we're releasing, built from a clean commit.
$long = (& $cli --version | Out-String).Trim()
if ($long -notmatch ('^cliws ' + [regex]::Escape($version) + '( |$)')) {
    throw "cliws --version says '$long', expected version $version"
}
if ($long -match '-dirty\)') { Write-Problem "This build is marked dirty: $long" }
if ($long -notmatch '\(') { Write-Problem "This build has no git commit in its version: $long" }
Write-Host "   $long"

# A downloaded exe has to start without the VC++ Redistributable installed.
# build.rs (cliws) and tauri-build (cliws-app) link the VC runtime statically.
foreach ($exe in @($cli, $app)) {
    $text = [System.Text.Encoding]::ASCII.GetString([System.IO.File]::ReadAllBytes($exe))
    if ($text.IndexOf('vcruntime140', [System.StringComparison]::OrdinalIgnoreCase) -ge 0) {
        throw "$(Split-Path -Leaf $exe) imports vcruntime140.dll, so it won't start on a PC without the VC++ Redistributable. Check static_vc_runtime() in build.rs."
    }
}

# --- Package: the zip ----------------------------------------------------------

$dist = Join-Path $root 'dist'
New-Item -ItemType Directory -Force $dist | Out-Null
$name = "cliws-$version-windows-x64"
$zip = Join-Path $dist "$name.zip"
$setup = Join-Path $dist "$name-setup.exe"
$notes = Join-Path $dist "cliws-$version-notes.md"
foreach ($old in @($zip, $setup, $notes)) {
    if (Test-Path $old) { Remove-Item -LiteralPath $old -Force }
}

# docs\ goes in as a folder: README.md links to the guides in it.
$files = @($cli, $app, (Join-Path $root 'README.md'), (Join-Path $root 'CHANGELOG.md'), (Join-Path $root 'docs'))
$license = Join-Path $root 'LICENSE'
if (Test-Path $license) { $files += $license }
else { Write-Problem 'No LICENSE file: the downloads would ship without one' }
Compress-Archive -Path $files -DestinationPath $zip -CompressionLevel Optimal

# --- Package: the installer (Inno Setup, scripts\cliws-setup.iss) ---------------

function Find-Iscc {
    $command = Get-Command 'ISCC.exe' -ErrorAction SilentlyContinue
    if ($command) { return $command.Path }
    foreach ($base in @(${env:ProgramFiles(x86)}, $env:ProgramFiles, (Join-Path $env:LOCALAPPDATA 'Programs'))) {
        if (-not $base) { continue }
        $candidate = Join-Path $base 'Inno Setup 6\ISCC.exe'
        if (Test-Path $candidate) { return $candidate }
    }
    return $null
}

if ($Installer) {
    $iscc = Find-Iscc
    if (-not $iscc) { throw 'Inno Setup (ISCC.exe) not found. The release workflow installs it: choco install innosetup' }
    Write-Host '== Inno Setup: the installer'
    # Windows file versions are numbers only: 0.3.0-beta.1 -> 0.3.0.
    $fileVersion = ($version -split '[-+]')[0]
    Invoke-Checked $iscc @('/Q', "/DAppVersion=$version", "/DFileVersion=$fileVersion",
        "/DSourceDir=$root", "/DOutputDir=$dist", (Join-Path $root 'scripts\cliws-setup.iss'))
    if (-not (Test-Path $setup)) { throw "Inno Setup didn't write $setup" }
} else {
    $setup = $null # built on GitHub only
}

# --- Release notes ---------------------------------------------------------------

function Get-Sha256([string]$Path) {
    (Get-FileHash -Algorithm SHA256 -LiteralPath $Path).Hash.ToLowerInvariant()
}

$downloads = @()
$hashes = @()
if ($setup) {
    $downloads += "- **``$name-setup.exe``**, the installer: installs for your account without admin rights, adds CLI Workspaces to the Start menu and ``cliws`` to your PATH, and updates an older version in place. Uninstall it from Settings > Apps."
    $hashes += "- ``$name-setup.exe``: ``$(Get-Sha256 $setup)``"
}
$downloads += "- **``$name.zip``**, the portable version: unzip it and put ``cliws.exe`` and ``cliws-app.exe`` together in a folder on your PATH."
$hashes += "- ``$name.zip``: ``$(Get-Sha256 $zip)``"

$howToStart = 'run `cliws` in a new terminal'
if ($setup) { $howToStart = 'open CLI Workspaces from the Start menu, or ' + $howToStart }

$install = @"
---

**Download** (Windows 10 1809 or later, or Windows 11; x64):

$($downloads -join "`n")

Then $howToStart (``cliws tui`` keeps it in the terminal). The window uses Microsoft Edge WebView2, which Windows 11 and most Windows 10 PCs already have. Step by step, with Windows 10 notes: [Install](https://github.com/haidang9b/cli-workspaces/blob/master/docs/install.md#download-windows-10-and-11).

The programs aren't code-signed yet, so Windows SmartScreen may warn before the first start: choose **More info**, then **Run anyway**.

SHA-256:

$($hashes -join "`n")
"@
[System.IO.File]::WriteAllText($notes, ($body + "`n`n" + ($install -replace "`r`n", "`n") + "`n"), $utf8)

foreach ($file in @($setup, $zip)) {
    if (-not $file) { continue }
    $size = '{0:N1} MB' -f ((Get-Item -LiteralPath $file).Length / 1MB)
    Write-Host "== $file ($size)"
    Write-Host "   SHA-256 $(Get-Sha256 $file)"
}
Write-Host "== $notes"
if (-not $isRelease) {
    Write-Host '   A test build. For a release: build.cmd dist -Tag v<version> (see CHANGELOG.md)'
}
