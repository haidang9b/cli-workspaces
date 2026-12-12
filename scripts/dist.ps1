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

    cliws-<version>-windows-x64.zip   cliws.exe, cliws-app.exe, README.md, CHANGELOG.md
                                      (and LICENSE once there is one)
    cliws-<version>-notes.md          the release notes: this version's CHANGELOG.md
                                      section, then how to install, then the zip's SHA-256

  .github/workflows/release.yml runs this same script on GitHub, so a manual
  release and an automatic one are built the same way. Windows PowerShell 5.1
  compatible.
#>
param(
    [string]$Tag = ''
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

# --- Package ------------------------------------------------------------------

$dist = Join-Path $root 'dist'
New-Item -ItemType Directory -Force $dist | Out-Null
$name = "cliws-$version-windows-x64"
$zip = Join-Path $dist "$name.zip"
$notes = Join-Path $dist "cliws-$version-notes.md"
foreach ($old in @($zip, $notes)) {
    if (Test-Path $old) { Remove-Item -LiteralPath $old -Force }
}

$files = @($cli, $app, (Join-Path $root 'README.md'), (Join-Path $root 'CHANGELOG.md'))
$license = Join-Path $root 'LICENSE'
if (Test-Path $license) { $files += $license }
else { Write-Warning 'No LICENSE file: the zip ships without one' }
Compress-Archive -Path $files -DestinationPath $zip -CompressionLevel Optimal

$sha256 = (Get-FileHash -Algorithm SHA256 -LiteralPath $zip).Hash.ToLowerInvariant()

$install = @"
---

**Install** (Windows 10 1809 or later, or Windows 11; x64): download ``$name.zip`` below, unzip it, and put ``cliws.exe`` and ``cliws-app.exe`` together in a folder on your PATH, such as ``%USERPROFILE%\.local\bin``. Run ``cliws`` to open the window, or ``cliws tui`` to stay in the terminal. The window uses Microsoft Edge WebView2, which comes with Windows 11. A copy-paste PowerShell install, Windows 10 notes, updating and uninstalling: [README, Download](https://github.com/haidang9b/cli-workspaces#download-windows-10-and-11).

The programs aren't code-signed yet, so Windows SmartScreen may warn before the first start: choose **More info**, then **Run anyway**. Or run ``Unblock-File $name.zip`` in PowerShell before unzipping.

SHA-256 of ``$name.zip``: ``$sha256``
"@
[System.IO.File]::WriteAllText($notes, ($body + "`n`n" + ($install -replace "`r`n", "`n") + "`n"), $utf8)

$size = '{0:N1} MB' -f ((Get-Item -LiteralPath $zip).Length / 1MB)
Write-Host "== $zip ($size)"
Write-Host "   SHA-256 $sha256"
Write-Host "== $notes"
if (-not $isRelease) {
    Write-Host '   A test build. For a release: build.cmd dist -Tag v<version> (see CHANGELOG.md)'
}
