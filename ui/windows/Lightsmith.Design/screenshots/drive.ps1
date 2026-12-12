# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Lightsmith contributors
# Helpers for driving Lightsmith.Design with real (simulated) mouse and keyboard input, and capturing its window.
# Dot-source this file, then use Start-App, Shot, Click, Drag, Type-Text, Press-Key, Stop-App.
# Only ever touches processes named Lightsmith.Design.

Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms
if (-not ('Drv2' -as [type])) {
    Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class Drv2 {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
    [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
    [DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint dx, uint dy, int data, UIntPtr extra);
    [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr h, int attr, out RECT r, int size);
}
'@
}
[Drv2]::SetProcessDPIAware() | Out-Null

$script:Exe = Join-Path $PSScriptRoot '..\bin\Release\net10.0-windows10.0.19041.0\win-x64\Lightsmith.Design.exe'
$script:Out = $PSScriptRoot

function Get-App { Get-Process -Name 'Lightsmith.Design' -ErrorAction SilentlyContinue | Select-Object -First 1 }

function Stop-App { Get-Process -Name 'Lightsmith.Design' -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep -Milliseconds 300 }

function Start-App([string]$Arguments = '', [int]$Wait = 1800) {
    Stop-App
    $p = if ($Arguments) { Start-Process $script:Exe -ArgumentList $Arguments -PassThru } else { Start-Process $script:Exe -PassThru }
    $deadline = (Get-Date).AddSeconds(15)
    while ($p.MainWindowHandle -eq 0 -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 200; $p.Refresh() }
    [Drv2]::SetWindowPos($p.MainWindowHandle, [IntPtr](-1), 60, 40, 0, 0, 0x0001) | Out-Null   # topmost, keep size
    [Drv2]::SetForegroundWindow($p.MainWindowHandle) | Out-Null
    Start-Sleep -Milliseconds $Wait
}

function Get-Frame {
    $p = Get-App
    $r = New-Object Drv2+RECT
    [Drv2]::DwmGetWindowAttribute($p.MainWindowHandle, 9, [ref]$r, 16) | Out-Null
    $r
}

function Focus-App {
    $h = (Get-App).MainWindowHandle
    if ([Drv2]::IsIconic($h)) { [Drv2]::ShowWindow($h, 9) | Out-Null; Start-Sleep -Milliseconds 500 }   # restore if someone minimised it
    [Drv2]::SetForegroundWindow($h) | Out-Null; Start-Sleep -Milliseconds 120
}

# Capture the window to <name>.png in this folder (or to a full path).
function Shot([string]$Name) {
    $r = Get-Frame
    $bmp = New-Object System.Drawing.Bitmap ($r.R - $r.L), ($r.B - $r.T - 1)   # last row belongs to whatever is behind the window
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($r.L, $r.T, 0, 0, $bmp.Size)
    $file = if ([IO.Path]::IsPathRooted($Name)) { $Name } else { Join-Path $script:Out "$Name.png" }
    $bmp.Save($file, [System.Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose(); $bmp.Dispose()
    $file
}

# Coordinates are window-relative: the same numbers you read off a screenshot.
# Moves with injected absolute mouse input (not SetCursorPos), so the app sees real pointer-move events while dragging.
function Move-To([int]$X, [int]$Y) {
    $r = Get-Frame
    $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $ax = [uint32][Math]::Round(($r.L + $X) * 65535 / ($b.Width - 1))
    $ay = [uint32][Math]::Round(($r.T + $Y) * 65535 / ($b.Height - 1))
    [Drv2]::mouse_event(0x8001, $ax, $ay, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 40
}

function Click([int]$X, [int]$Y, [int]$Wait = 350) {
    Focus-App
    Move-To $X $Y
    [Drv2]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 50
    [Drv2]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds $Wait
}

# Press at the first point, move through the others, release at the last. Pass -Hold to take a screenshot mid-drag.
function Drag([int[]]$Points, [string]$HoldShot = '', [int]$Wait = 350) {
    Focus-App
    Move-To $Points[0] $Points[1]
    [Drv2]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 80
    for ($i = 2; $i -lt $Points.Length; $i += 2) {
        $x0 = $Points[$i - 2]; $y0 = $Points[$i - 1]; $x1 = $Points[$i]; $y1 = $Points[$i + 1]
        for ($s = 1; $s -le 12; $s++) { Move-To ([int]($x0 + ($x1 - $x0) * $s / 12)) ([int]($y0 + ($y1 - $y0) * $s / 12)); Start-Sleep -Milliseconds 12 }
    }
    if ($HoldShot) { Start-Sleep -Milliseconds 200; Shot $HoldShot | Out-Null }
    [Drv2]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds $Wait
}

function Scroll([int]$X, [int]$Y, [int]$Notches) {
    Focus-App
    Move-To $X $Y
    for ($i = 0; $i -lt [Math]::Abs($Notches); $i++) { [Drv2]::mouse_event(0x0800, 0, 0, $(if ($Notches -lt 0) { -120 } else { 120 }), [UIntPtr]::Zero); Start-Sleep -Milliseconds 40 }
    Start-Sleep -Milliseconds 400
}

# SendKeys syntax: plain text, {ENTER}, {TAB}, ^a ...
function Type-Text([string]$Keys, [int]$Wait = 300) { Focus-App; [System.Windows.Forms.SendKeys]::SendWait($Keys); Start-Sleep -Milliseconds $Wait }
