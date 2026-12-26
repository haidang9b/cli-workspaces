[CLI Workspaces](../README.md) › [Documentation](../README.md#-documentation)

# Install

## Download (Windows 10 and 11)

Each version is on the [Releases page](https://github.com/haidang9b/cli-workspaces/releases) with its notes and two downloads: an installer and a portable zip. You need Windows 11, or Windows 10 version 1809 or later (`winver` shows yours), on x64.

### Installer (recommended)

1. Download `cliws-<version>-windows-x64-setup.exe` from the latest release and run it. It installs for your account only, so it asks for no admin rights.
2. Keep **Add cliws to my PATH** ticked, so any terminal can run `cliws`.
3. Open **CLI Workspaces** from the Start menu, or run `cliws` in a new terminal window.

It installs into `%LOCALAPPDATA%\Programs\cli-workspaces`. **Update:** run the newer installer; it replaces the old version (close the window first, or let the installer close it). **Uninstall:** Settings > Apps > CLI Workspaces, which also takes it out of your PATH. Your workspaces and profiles stay in `%APPDATA%\cli-workspaces` until you delete that folder.

### Portable zip

No installer, nothing in Settings > Apps: two programs in a folder.

1. Download `cliws-<version>-windows-x64.zip` from the latest release.
2. Paste this into PowerShell. It unzips the newest download into `%LOCALAPPDATA%\Programs\cli-workspaces` (the installer's folder) and adds that folder to your PATH.
   ```powershell
   $zip = Get-ChildItem "$env:USERPROFILE\Downloads\cliws-*-windows-x64.zip" |
       Sort-Object LastWriteTime | Select-Object -Last 1
   $dir = "$env:LOCALAPPDATA\Programs\cli-workspaces"

   Unblock-File $zip.FullName                                 # no SmartScreen warning
   Expand-Archive $zip.FullName -DestinationPath $dir -Force  # -Force replaces an older version

   # Add the folder to your PATH, the first time only
   $path = [Environment]::GetEnvironmentVariable('Path', 'User')
   if (($path -split ';') -notcontains $dir) {
       [Environment]::SetEnvironmentVariable('Path', ("$path".TrimEnd(';') + ";$dir").TrimStart(';'), 'User')
   }
   ```
3. Open a new terminal, so it sees the new PATH, and check:
   ```powershell
   cliws --version   # e.g. cliws 0.2.0 (39af124)
   cliws doctor      # the AI CLIs it found
   cliws             # opens the window
   ```

Or unzip it by hand and put `cliws.exe` and `cliws-app.exe` together in any folder on your PATH: `cliws` looks for `cliws-app.exe` next to itself.

**Update:** download the new zip and run step 2 again. **Uninstall:** delete `%LOCALAPPDATA%\Programs\cli-workspaces` and take it out of your PATH (Start, then "Edit environment variables for your account"). Your workspaces and profiles stay in `%APPDATA%\cli-workspaces` until you delete that folder too.

### Either way

- **Not code-signed yet.** Windows SmartScreen may warn before the installer or the first start: choose **More info**, then **Run anyway**. (`Unblock-File` in the zip steps avoids it.)
- **WebView2.** The window runs on the Microsoft Edge WebView2 Runtime. Windows 11 has it, and so do most Windows 10 PCs, since Edge updates install it. The installer tells you if it's missing. Install it with `winget install Microsoft.EdgeWebView2Runtime`. `cliws tui` needs no WebView2.
- **On Windows 10**, Settings offers Acrylic but not Mica, which is Windows 11 only. `cliws ws open` opens a colored tab only inside [Windows Terminal](https://aka.ms/terminal) (`winget install Microsoft.WindowsTerminal`); in other consoles it starts the shell right there.

## Build from source

On Windows you need:

1. **Rust**: `winget install Rustlang.Rustup`
2. **Visual Studio C++ Build Tools** (Rust needs its linker). Run this and click **Yes** on the admin prompt:
   ```cmd
   winget install Microsoft.VisualStudio.2022.BuildTools --override "--passive --wait --norestart --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
   ```
3. **git** on PATH, for the repository and branch columns (optional).

Then build both programs, `cliws` (the command) and `cliws-app` (the window), and put them in the same folder on your PATH:

```cmd
git clone https://github.com/haidang9b/cli-workspaces.git
cd cli-workspaces
.\build.cmd release
.\build.cmd app
copy target\release\cliws.exe %USERPROFILE%\.local\bin\
copy target\release\cliws-app.exe %USERPROFILE%\.local\bin\
cliws --version
```

`%USERPROFILE%\.local\bin` is where Claude Code installs itself, so it's usually on PATH already. Any folder on PATH works. `cliws` looks for `cliws-app.exe` next to itself.

`cliws --version` prints the version and the git commit the build came from, such as `cliws 0.2.0 (15a8575)`; `-dirty` means it was built with uncommitted changes. The window shows the same when you point at its name in the title bar. Both programs always share one version; see [CHANGELOG.md](../CHANGELOG.md).

The desktop window uses Microsoft Edge WebView2, which comes with Windows 11. The first `.\build.cmd app` takes a few minutes. To pin it to Start, right-click `cliws-app.exe` and choose **Pin to Start**.
