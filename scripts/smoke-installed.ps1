# smoke-installed.ps1 - TB-098: post-swap installed-bin smoke assertions.
# Asserts the DEPLOYED forkless.exe (not target/) answers doctor +
# governor queue green. ASCII-only (TB-100). Exit 0 = all assertions pass.
$ErrorActionPreference = 'Continue'
$bin = Join-Path $env:USERPROFILE '.local\bin\forkless.exe'
$fail = 0
function Assert-Contains($name, $text, $needle) {
  if ($text -match [regex]::Escape($needle)) {
    Write-Output "PASS $name"
  } else {
    Write-Output "FAIL $name (missing: $needle)"
    $script:fail++
  }
}
$doctor = & $bin -c doctor 2>&1 | Out-String
Assert-Contains 'doctor-all-hold' $doctor 'all hold'
Assert-Contains 'doctor-60-cells' $doctor '60 cells'
$queue = & $bin governor queue 2>&1 | Out-String
Assert-Contains 'governor-queue' $queue 'governor queue'
$ver = & $bin -c 'git --version' 2>&1 | Out-String
Assert-Contains 'git-version' $ver 'git version'
if ($fail -eq 0) { Write-Output 'SMOKE_OK'; exit 0 } else { Write-Output "SMOKE_FAIL count=$fail"; exit 1 }
