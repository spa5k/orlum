# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Orlum contributors
# Renders src\cards.html to the PNGs in this folder with headless Microsoft Edge.
param([string[]]$Only = @())
$ErrorActionPreference = 'Stop'
$cards = @(
    @{ Id = 'og';       File = 'og-image.png';              W = 1200; H = 630 },
    @{ Id = 'github';   File = 'github-social-preview.png'; W = 1280; H = 640 },
    @{ Id = 'hero';     File = 'release-hero.png';          W = 1600; H = 900 },
    @{ Id = 'keyboard'; File = 'card-keyboard.png';         W = 1600; H = 900 },
    @{ Id = 'profiles'; File = 'card-profiles.png';         W = 1600; H = 900 },
    @{ Id = 'devices';  File = 'card-devices.png';          W = 1600; H = 900 },
    @{ Id = 'themes';   File = 'card-themes.png';           W = 1600; H = 900 },
    @{ Id = 'agents';   File = 'card-agents.png';           W = 1600; H = 900 }
) | Where-Object { $Only.Count -eq 0 -or $Only -contains $_.Id }
$here = $PSScriptRoot
$cards | ForEach-Object -ThrottleLimit 4 -Parallel {
    Add-Type -AssemblyName System.Drawing
    $c = $_
    $tmp = Join-Path ([IO.Path]::GetTempPath()) "orlum-card-$($c.Id)-$PID"
    New-Item -ItemType Directory $tmp -Force | Out-Null
    $raw = Join-Path $tmp 'raw.png'
    $url = ([Uri](Join-Path $using:here 'src\cards.html')).AbsoluteUri + "?card=$($c.Id)"
    # Headless Edge takes its own frame off the window height, so render taller and cut.
    $edge = Join-Path ${env:ProgramFiles(x86)} 'Microsoft\Edge\Application\msedge.exe'
    Start-Process $edge -Wait -ArgumentList @('--headless=new', '--disable-gpu', '--hide-scrollbars', '--allow-file-access-from-files',
        '--force-device-scale-factor=1', '--no-first-run', "--user-data-dir=`"$tmp\profile`"", "--window-size=$($c.W),$($c.H + 200)",
        '--virtual-time-budget=3000', "--screenshot=`"$raw`"", "`"$url`"")
    $img = [Drawing.Bitmap]::FromFile($raw)
    $cut = $img.Clone([Drawing.Rectangle]::new(0, 0, $c.W, $c.H), [Drawing.Imaging.PixelFormat]::Format24bppRgb)
    $img.Dispose()
    $out = Join-Path $using:here $c.File
    $cut.Save($out, [Drawing.Imaging.ImageFormat]::Png); $cut.Dispose()
    Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
    '{0} {1}x{2} {3:n0} KB' -f $c.File, $c.W, $c.H, ((Get-Item $out).Length / 1KB)
}
