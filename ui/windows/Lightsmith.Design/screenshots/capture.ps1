# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Lightsmith contributors
# Launches Lightsmith.Design once per shot, captures its window, and closes that instance again.
#   pwsh capture.ps1                      every page, dark and light, 1280x820
#   pwsh capture.ps1 -Size 1000x700 -Suffix -small -Only home,mouse
param(
    [string[]]$Only = @(),
    [string[]]$Themes = @('dark', 'light'),
    [string]$Size = '1280x820',
    [string]$Suffix = ''
)

. (Join-Path $PSScriptRoot 'drive.ps1')

$shots = @(
    @{ Name = '01-home';             Args = '--page home' },
    @{ Name = '02-mouse';            Args = '--page mouse' },
    @{ Name = '02b-mouse-settings';  Args = '--page mouse --scroll 2000' },
    @{ Name = '03-keyboard';         Args = '--page keyboard --demo' },
    @{ Name = '04-headset';          Args = '--page headset' },
    @{ Name = '04b-headset-settings'; Args = '--page headset --scroll 2000' },
    @{ Name = '05-microphone';       Args = '--page mic' },
    @{ Name = '05b-microphone-test'; Args = '--page mic --scroll 2000' },
    @{ Name = '06-graphics-card';    Args = '--page gpu' },
    @{ Name = '06b-graphics-lighting'; Args = '--page gpu --scroll 2000' },
    @{ Name = '07-pc-lights';        Args = '--page pc --tab 0' },
    @{ Name = '07b-pc-light-strips'; Args = '--page pc --tab 0 --scroll 2000' },
    @{ Name = '07c-pc-cooling';      Args = '--page pc --tab 1 --scroll 2000' },
    @{ Name = '08-system-health';    Args = '--page health' },
    @{ Name = '08b-system-health-fans'; Args = '--page health --scroll 2000' },
    @{ Name = '09-lighting';         Args = '--page lighting' },
    @{ Name = '09b-lighting-devices'; Args = '--page lighting --scroll 2000' },
    @{ Name = '10-scenes';           Args = '--page scenes' },
    @{ Name = '11-add-device';       Args = '--page add'; Wait = 5200 },
    @{ Name = '11b-add-device-help'; Args = '--page add --scroll 2000'; Wait = 5200 },
    @{ Name = '12-settings';         Args = '--page settings' },
    @{ Name = '12b-settings-about';  Args = '--page settings --scroll 2000' }
)

foreach ($theme in $Themes) {
    foreach ($shot in $shots) {
        $file = "$($shot.Name)-$theme$Suffix"
        if ($Only.Count -gt 0 -and -not ($Only | Where-Object { $file -like "*$_*" })) { continue }
        $wait = if ($shot.Wait) { $shot.Wait } else { 2000 }
        Start-App "$($shot.Args) --theme $theme --size $Size" $wait
        Shot $file | Out-Null
        Write-Output "$file.png"
    }
}
Stop-App
