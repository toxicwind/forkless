# deploy-forkless.ps1 — TB-096: rename-swap atomic exe deploy with hash verify.
#
# Running exes cannot be overwritten on Windows (ERROR_SHARING_VIOLATION),
# but they CAN be renamed aside: stage to a unique sibling, rename the
# live exe to .old-<guid>, move stage into place, verify sha256, then
# remove the old copy when shells release it (else leave it receipted).
#
# Usage:
#   powershell -File scripts/deploy-forkless.ps1 [-Source <built.exe>] [-Dest <installed.exe>]
# Defaults: Source = bazel-bin\forkless.exe (fallback target\release\forkless.exe)
#           Dest   = $env:LOCALAPPDATA\..\.local\bin\forkless.exe (resolved below)
param(
  [string]$Source = '',
  [string]$Dest = ''
)
$ErrorActionPreference = 'Stop'
if (-not $Source) {
  foreach ($cand in @('bazel-bin\forkless.exe', 'target\release\forkless.exe')) {
    if (Test-Path $cand) { $Source = $cand; break }
  }
}
if (-not $Dest) {
  $Dest = Join-Path $env:USERPROFILE '.local\bin\forkless.exe'
}
if (-not (Test-Path $Source)) { throw "source missing: $Source" }
$stamp = [guid]::NewGuid().ToString('N').Substring(0, 8)
$stage = "$Dest.stage-$stamp"
$old = "$Dest.old-$stamp"
Write-Output "deploy: $Source -> $Dest"
Copy-Item -Force $Source $stage
Rename-Item $Dest $old
Move-Item $stage $Dest
$h1 = (Get-FileHash $Source -Algorithm SHA256).Hash
$h2 = (Get-FileHash $Dest -Algorithm SHA256).Hash
Write-Output "src_hash=$h1"
Write-Output "dst_hash=$h2"
if ($h1 -ne $h2) { throw "HASH MISMATCH after swap" }
Write-Output "MATCH=True"
try {
  Remove-Item $old -Force -ErrorAction Stop
  Write-Output "old removed: $old"
} catch {
  Write-Output "old kept (locked by running shells): $old -- $($_.Exception.Message)"
}
Write-Output "DEPLOY_OK"
