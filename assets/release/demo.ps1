# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Orlum contributors
# Starts an isolated Orlum on demo devices with the app in front of it, for release pictures.
# It never touches real hardware: an ORLUM_INSTANCE daemon only opens virtual devices.
param(
    [Parameter(Mandatory)][string]$DataDir,
    [string]$Bin = "$env:ProgramFiles\Orlum",
    [ValidateSet('dark', 'light')][string]$Theme = 'dark',
    [switch]$Stop
)
$ErrorActionPreference = 'Stop'
$env:ORLUM_HOME = $DataDir
$env:ORLUM_INSTANCE = 'release-shots'
$pids = Join-Path $DataDir 'pids.txt'
if ($Stop) {
    Get-Content $pids | ForEach-Object { Stop-Process -Id $_ -Force -ErrorAction SilentlyContinue }
    return
}
New-Item -ItemType Directory (Join-Path $DataDir 'ui') -Force | Out-Null
Set-Content (Join-Path $DataDir 'config.toml') @"
[virtual]
enabled = true
devices = [
  { kind = "keyboard", name = "Desk keyboard" },
  { kind = "mouse", name = "Mouse" },
  { kind = "headset", name = "Headset" },
  { kind = "strip", name = "Desk strip" },
  { kind = "dram", name = "Memory 1" },
  { kind = "dram", name = "Memory 2" },
  { kind = "gpu", name = "Graphics card" },
  { kind = "system", name = "This PC" },
]
"@
Set-Content (Join-Path $DataDir 'ui\settings.json') (@{ schema = 1; theme = $Theme; keepInTray = $false } | ConvertTo-Json)
$d = Start-Process "$Bin\orlumd.exe" 'run' -PassThru -WindowStyle Hidden -RedirectStandardError (Join-Path $DataDir 'daemon.log')
Start-Sleep 3
$o = "$Bin\orlum.exe"
& $o profile add --all | Out-Null
$a = Start-Process "$Bin\ui\Orlum.UI.exe" -PassThru
Set-Content $pids @($d.Id, $a.Id)
"daemon $($d.Id), app $($a.Id)"
