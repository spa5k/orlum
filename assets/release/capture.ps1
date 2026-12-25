# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Orlum contributors
# Takes the pictures in shots\ from the demo started by demo.ps1. It uses UI Automation and
# PrintWindow, so the window may stay behind others and the mouse is not touched.
param(
    [Parameter(Mandatory)][string]$DataDir,
    [string]$OutDir = (Join-Path $PSScriptRoot 'shots'),
    [string[]]$Only = @(),
    [string]$Suffix = '',
    [string]$Bin = "$env:ProgramFiles\Orlum"
)
$ErrorActionPreference = 'Stop'
$env:ORLUM_HOME = $DataDir
$env:ORLUM_INSTANCE = 'release-shots'
$orlum = "$Bin\orlum.exe"
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class Win {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
    [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr h, int attr, out RECT r, int size);
}
"@
$appPid = [int](Get-Content (Join-Path $DataDir 'pids.txt'))[1]
$AE = [Windows.Automation.AutomationElement]
$root = $AE::RootElement.FindFirst('Children', [Windows.Automation.PropertyCondition]::new($AE::ProcessIdProperty, $appPid))
$hwnd = [IntPtr]$root.Current.NativeWindowHandle

function Find-Item([string]$Name, [string]$Type) {
    $c = [Windows.Automation.AndCondition]::new(
        [Windows.Automation.PropertyCondition]::new($AE::NameProperty, $Name),
        [Windows.Automation.PropertyCondition]::new($AE::ControlTypeProperty, [Windows.Automation.ControlType]::$Type))
    foreach ($i in 1..25) {
        $e = $root.FindFirst('Descendants', $c)
        if ($e) { return $e }
        Start-Sleep -Milliseconds 200
    }
    throw "no $Type '$Name'"
}
# UI Automation leaves a keyboard focus box on what it used. The search box has none, so park it there.
function Hide-Focus {
    (Find-Item 'Search' 'Edit').SetFocus()
    Start-Sleep -Milliseconds 500
}
function Open-Page([string]$Name) {
    (Find-Item $Name 'ListItem').GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern).Select()
    Start-Sleep -Milliseconds 900
    Hide-Focus
}
function Push-Button([string]$Name) {
    (Find-Item $Name 'Button').GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Start-Sleep -Milliseconds 1200
}
function Open-Row([string]$Name) {
    $c = [Windows.Automation.PropertyCondition]::new($AE::NameProperty, $Name)
    foreach ($e in $root.FindAll('Descendants', $c)) {
        $x = $null
        if ($e.TryGetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern, [ref]$x)) { $x.Expand(); Start-Sleep -Milliseconds 800; Hide-Focus; return }
    }
    Write-Warning "nothing to open for '$Name'"
}
function Set-Size([int]$W, [int]$H) {
    [Win]::SetWindowPos($hwnd, [IntPtr]::Zero, 0, 0, $W, $H, 0x0002 -bor 0x0004 -bor 0x0010) | Out-Null
    Start-Sleep -Milliseconds 700
}
function Save-Shot([string]$Name) {
    $w = New-Object Win+RECT; $f = New-Object Win+RECT
    [Win]::GetWindowRect($hwnd, [ref]$w) | Out-Null
    [Win]::DwmGetWindowAttribute($hwnd, 9, [ref]$f, 16) | Out-Null
    $full = New-Object Drawing.Bitmap ($w.R - $w.L), ($w.B - $w.T)
    $g = [Drawing.Graphics]::FromImage($full)
    $dc = $g.GetHdc(); [Win]::PrintWindow($hwnd, $dc, 2) | Out-Null; $g.ReleaseHdc($dc); $g.Dispose()
    # Drop the invisible resize border and the one-pixel frame.
    $crop = [Drawing.Rectangle]::new($f.L - $w.L + 1, $f.T - $w.T + 1, $f.R - $f.L - 2, $f.B - $f.T - 2)
    $cut = $full.Clone($crop, [Drawing.Imaging.PixelFormat]::Format24bppRgb)
    $path = Join-Path $OutDir "$Name$Suffix.png"
    $cut.Save($path, [Drawing.Imaging.ImageFormat]::Png)
    $cut.Dispose(); $full.Dispose()
    "$path $($crop.Width)x$($crop.Height)"
}

$shots = [ordered]@{
    'home'     = { & $orlum profile load sunset | Out-Null; Set-Size 1280 800; Open-Page 'Home'; Start-Sleep 1; Save-Shot 'home' }
    'keyboard' = { & $orlum profile load sunset | Out-Null; Set-Size 1280 860; Open-Page 'Home'; Push-Button 'Desk keyboard'; Start-Sleep 1; Save-Shot 'keyboard' }
    'lighting' = { & $orlum profile load northern-lights | Out-Null; Set-Size 1280 860; Open-Page 'Lighting'; Start-Sleep 2; Save-Shot 'lighting' }
    'profiles' = { & $orlum profile load ocean | Out-Null; Set-Size 1280 1000; Open-Page 'Profiles'; Start-Sleep 2; Save-Shot 'profiles' }
    'mouse'    = { & $orlum profile load sunset | Out-Null; Set-Size 1280 860; Open-Page 'Home'; Push-Button 'Mouse'; Start-Sleep 1; Save-Shot 'mouse' }
    'graphics' = { Set-Size 1280 860; Open-Page 'Home'; Push-Button 'Graphics card'; Start-Sleep 1; Save-Shot 'graphics' }
    'system'   = { Set-Size 1280 860; Open-Page 'System'; Open-Row 'Processor'; Start-Sleep 1; Save-Shot 'system' }
}
foreach ($name in $shots.Keys) {
    if ($Only.Count -eq 0 -or $Only -contains $name) { & $shots[$name] }
}
