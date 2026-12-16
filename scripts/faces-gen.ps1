<#
.SYNOPSIS
  BUG-10 face generator: emits .cmd + .ps1 Win32 faces for every extensionless
  text-shim verb in ~/.local/bin, following the proven wsudo pattern
  (face -> Git Bash -> extensionless sh shim).

.DESCRIPTION
  Idempotent: existing faces are skipped, never overwritten.
  Skips: directories, files with extensions (incl. .bak* junk), and binaries
  (MZ/ELF magic) - binaries like `forkless` are invoked by full path or .exe
  and must not gain a bash-bridged face.

  Velamen: if a face file somehow exists with unexpected content this script
  still skips it (skip-existing); no file is ever replaced, so no .bak is
  needed for generation. The script itself is versioned; re-runs are no-ops.

.PARAMETER BinDir
  Target directory. Default: $HOME\.local\bin

.PARAMETER DryRun
  Print the plan without writing files.

.PARAMETER Quiet
  Suppress per-verb lines.

.EXAMPLE
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts\faces-gen.ps1 -DryRun
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts\faces-gen.ps1
#>
[CmdletBinding()]
param(
    [string]$BinDir = (Join-Path $HOME '.local\bin'),
    [switch]$DryRun,
    [switch]$Quiet
)

$ErrorActionPreference = 'Stop'
$BashExe = 'C:\Program Files\Git\bin\bash.exe'

if (-not (Test-Path -LiteralPath $BashExe)) {
    throw "Git Bash not found at $BashExe - face pattern requires bash.exe (wsudo precedent)."
}
if (-not (Test-Path -LiteralPath $BinDir)) {
    throw "BinDir not found: $BinDir"
}

function Test-IsBinary {
    param([string]$Path)
    $bytes = [System.IO.File]::ReadAllBytes($Path)
    if ($bytes.Length -ge 2 -and $bytes[0] -eq 0x4D -and $bytes[1] -eq 0x5A) { return $true }  # MZ
    if ($bytes.Length -ge 4 -and $bytes[0] -eq 0x7F -and $bytes[1] -eq 0x45 -and $bytes[2] -eq 0x4C -and $bytes[3] -eq 0x46) { return $true }  # ELF
    return $false
}

$cmdTemplate = @'
@echo off
rem {NAME}.cmd - Win32 face of the {NAME} sh shim (BUG-10 faces-gen, wsudo pattern).
"{BASH}" "%~dp0{NAME}" %*
exit /b %ERRORLEVEL%
'@

$ps1Template = @'
# {NAME}.ps1 - PowerShell face of the {NAME} sh shim (BUG-10 faces-gen, wsudo pattern).
& '{BASH}' "$PSScriptRoot\{NAME}" @args
exit $LASTEXITCODE
'@

$counts = @{
    verbs_seen      = 0
    faces_created   = 0
    faces_existing  = 0
    skipped_binary  = 0
    skipped_bakjunk = 0
}
$created = @()
$skippedBinary = @()

$verbs = Get-ChildItem -LiteralPath $BinDir -Force -File |
    Where-Object { $_.Extension -eq '' } |
    Sort-Object Name

foreach ($verb in $verbs) {
    $counts.verbs_seen++
    $name = $verb.Name

    # .bak junk guard: extensionless filter already excludes *.bak-* (they have
    # an extension), but belt-and-braces for any dotfile-style leftovers.
    if ($name -match '\.bak' -or $name -match '\.old-' -or $name -match '\.new\d*$') {
        $counts.skipped_bakjunk++
        if (-not $Quiet) { Write-Output "SKIP-BAKJUNK $name" }
        continue
    }

    if (Test-IsBinary -Path $verb.FullName) {
        $counts.skipped_binary++
        $skippedBinary += $name
        if (-not $Quiet) { Write-Output "SKIP-BINARY $name" }
        continue
    }

    $cmdPath = Join-Path $BinDir "$name.cmd"
    $ps1Path = Join-Path $BinDir "$name.ps1"

    if (Test-Path -LiteralPath $cmdPath) {
        $counts.faces_existing++
        if (-not $Quiet) { Write-Output "EXISTS-CMD $name.cmd" }
    } else {
        $content = $cmdTemplate -replace '\{NAME\}', $name -replace '\{BASH\}', $BashExe
        if ($DryRun) {
            Write-Output "PLAN-CREATE $name.cmd"
        } else {
            [System.IO.File]::WriteAllText($cmdPath, $content)
            $counts.faces_created++
            $created += "$name.cmd"
            if (-not $Quiet) { Write-Output "CREATED $name.cmd" }
        }
    }

    if (Test-Path -LiteralPath $ps1Path) {
        $counts.faces_existing++
        if (-not $Quiet) { Write-Output "EXISTS-PS1 $name.ps1" }
    } else {
        $content = $ps1Template -replace '\{NAME\}', $name -replace '\{BASH\}', $BashExe
        if ($DryRun) {
            Write-Output "PLAN-CREATE $name.ps1"
        } else {
            [System.IO.File]::WriteAllText($ps1Path, $content)
            $counts.faces_created++
            $created += "$name.ps1"
            if (-not $Quiet) { Write-Output "CREATED $name.ps1" }
        }
    }
}

Write-Output "--- SUMMARY (BinDir=$BinDir DryRun=$DryRun) ---"
Write-Output "verbs_seen=$($counts.verbs_seen)"
Write-Output "faces_created=$($counts.faces_created)"
Write-Output "faces_existing=$($counts.faces_existing)"
Write-Output "skipped_binary=$($counts.skipped_binary) [$($skippedBinary -join ',')]"
Write-Output "skipped_bakjunk=$($counts.skipped_bakjunk)"
if ($DryRun) { Write-Output "NOTE: dry run - no files written" }
