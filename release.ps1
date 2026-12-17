# Publishes a new version of Rustcrosoft Store on GitHub.
#   .\release.ps1 0.4.0 "What's new in this version"
# Sets the version, builds the setup, and creates the GitHub release with the setup and
# latest.json. Everyone's app then shows "Update to 0.4.0" in its title bar.
param(
    [Parameter(Mandatory = $true)][string]$Version,
    [string]$Notes = "Bug fixes and improvements."
)
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$env:Path = "$env:USERPROFILE\.cargo\bin;C:\Program Files\Git\cmd;C:\Program Files\GitHub CLI;$env:Path"

if ($Version -notmatch '^\d+\.\d+\.\d+$') { throw "Version must look like 1.2.3" }
$repo = (Get-Content github-repo.txt -Raw).Trim()
if (-not $repo) { throw "github-repo.txt is empty: put owner/repo in it." }
$utf8 = New-Object Text.UTF8Encoding $false

# 1. Version number in Cargo.toml (the app's own version) and the installer.
$cargo = [IO.File]::ReadAllText("$PWD\Cargo.toml")
$cargo = [regex]::Replace($cargo, '(?m)^version = "[^"]+"', "version = `"$Version`"", 1)
[IO.File]::WriteAllText("$PWD\Cargo.toml", $cargo, $utf8)
$iss = [IO.File]::ReadAllText("$PWD\installer.iss")
$iss = [regex]::Replace($iss, '#define AppVersion "[^"]+"', "#define AppVersion `"$Version`"")
[IO.File]::WriteAllText("$PWD\installer.iss", $iss, $utf8)

# 2. Build the exe and the setup.
& .\build-setup.ps1
if ($LASTEXITCODE -and $LASTEXITCODE -ne 0) { throw "Build failed" }
$setup = (Resolve-Path ..\Rustcrosoft-Store-Setup.exe).Path

# 3. latest.json: what the app reads to know about this version.
$sha = (Get-FileHash $setup -Algorithm SHA256).Hash.ToLower()
$url = "https://github.com/$repo/releases/download/v$Version/Rustcrosoft-Store-Setup.exe"
$json = "{`n  `"version`": `"$Version`",`n  `"url`": `"$url`",`n  `"sha256`": `"$sha`"`n}`n"
$latest = Join-Path $env:TEMP "latest.json"
[IO.File]::WriteAllText($latest, $json, $utf8)

# The app on its own, for people who don't want to install it.
$portable = Join-Path $env:TEMP "Rustcrosoft-Store-Portable.exe"
Copy-Item target\release\rustcrosoft-store.exe $portable -Force

# Release notes: release-notes\<version>.md if it exists, else -Notes.
$notesFile = "release-notes\$Version.md"
if (-not (Test-Path $notesFile)) {
    New-Item -ItemType Directory -Force release-notes | Out-Null
    [IO.File]::WriteAllText("$PWD\$notesFile", "## Rustcrosoft Store $Version`n`n$Notes`n", $utf8)
}

# 4. Save the code and publish the release (GitHub adds the source code zip itself).
git add -A
git commit -m "Rustcrosoft Store $Version" -m "Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>" | Out-Null
git tag "v$Version"
git push origin HEAD --tags
gh release create "v$Version" $setup $portable $latest --repo $repo --title "Rustcrosoft Store $Version" --notes-file $notesFile --latest
Write-Host "Released ${Version}:https://github.com/$repo/releases/tag/v$Version"
