# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Lightsmith contributors
# Launches Lightsmith.SamplesPro once per shot, captures its window, and closes that instance again.
param(
    [string]$Exe,
    [string[]]$Only = @(),
    [string]$Size = '1280x820',
    [string]$Suffix = ''
)

Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class Win {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
    [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr h, int attr, out RECT r, int size);
}
'@
[Win]::SetProcessDPIAware() | Out-Null

$shots = @(
    @{ Name = '1-home';            Args = '--page home' },
    @{ Name = '2-mouse';           Args = '--page mouse' },
    @{ Name = '3-keyboard';        Args = '--page keyboard --demo' },
    @{ Name = '4-headset';         Args = '--page headset' },
    @{ Name = '4b-microphone';     Args = '--page headset --scroll 2000' },
    @{ Name = '5-pc-lights';       Args = '--page pc --tab 0' },
    @{ Name = '5b-pc-cooling';     Args = '--page pc --tab 1' }
)

foreach ($theme in 'dark', 'light') {
    foreach ($shot in $shots) {
        $file = "$($shot.Name)-$theme$Suffix"
        if ($Only.Count -gt 0 -and -not ($Only | Where-Object { $file -like "*$_*" })) { continue }
        $p = Start-Process $Exe -ArgumentList "$($shot.Args) --theme $theme --size $Size" -PassThru
        $deadline = (Get-Date).AddSeconds(15)
        while ($p.MainWindowHandle -eq 0 -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 200; $p.Refresh() }
        $h = $p.MainWindowHandle
        [Win]::SetWindowPos($h, [IntPtr](-1), 60, 40, 0, 0, 0x0001) | Out-Null   # topmost, keep size
        [Win]::SetForegroundWindow($h) | Out-Null
        Start-Sleep -Milliseconds 1800
        $r = New-Object Win+RECT
        [Win]::DwmGetWindowAttribute($h, 9, [ref]$r, 16) | Out-Null
        $bmp = New-Object System.Drawing.Bitmap ($r.R - $r.L), ($r.B - $r.T)
        $g = [System.Drawing.Graphics]::FromImage($bmp)
        $g.CopyFromScreen($r.L, $r.T, 0, 0, $bmp.Size)
        $bmp.Save((Join-Path $PSScriptRoot "$file.png"), [System.Drawing.Imaging.ImageFormat]::Png)
        $g.Dispose(); $bmp.Dispose()
        Stop-Process -Id $p.Id -Force
        Write-Output "$file.png"
    }
}
