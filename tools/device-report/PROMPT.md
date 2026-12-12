# Lightsmith device report — prompt for your AI assistant

**How to use:** open an AI coding assistant on your Windows PC (Claude Code, Codex, Cursor, GitHub Copilot agent, …), paste **everything in this file** into it, and follow along. It takes about 5–10 minutes. At the end you get a zip on your Desktop; send that zip to the person who gave you this prompt.

Nothing is uploaded anywhere, nothing needs admin rights, and nothing is sent to your devices.

---

You are helping me collect information about the RGB lighting and gaming/PC peripherals on this Windows PC, so the developers of **Lightsmith** (an open-source RGB and device controller for Windows) can add support for my hardware. The result is a zip file on my Desktop that I will send to them myself.

## Rules (follow strictly)
- **Read-only.** Never send commands or data to any device, never change device, driver, BIOS or Windows settings, never run firmware updaters.
- **No installs, no admin** unless I explicitly agree in the optional capture step below; I install things myself.
- **Nothing leaves this PC.** Do not upload, email, post or open GitHub issues. I will send the zip myself.
- **Privacy:** the zip must not contain my user name, PC name, email, serial numbers, Wi-Fi names, IP addresses, file paths with my user name, or anything typed during captures. Check before zipping.
- **No reverse engineering of software:** do not decompile, disassemble or copy files from vendor apps or drivers. Observing USB traffic in the optional step is fine.
- Keep explanations short and in plain language. I may not be technical.

## Step 1 — run the collector script
1. Create the folder `%USERPROFILE%\Desktop\lightsmith-report` and save the script at the end of this prompt into it as `lightsmith-device-report.ps1`, exactly as given.
2. Tell me in two sentences what it does (read-only scan of devices and installed lighting software, removes personal info), then run it:
   `powershell -NoProfile -ExecutionPolicy Bypass -File "$env:USERPROFILE\Desktop\lightsmith-report\lightsmith-device-report.ps1" -OutDir "$env:USERPROFILE\Desktop\lightsmith-report" -NoZip`
   It takes up to a minute and prints the folder it wrote (under `%TEMP%`). Move that folder's contents into `Desktop\lightsmith-report\report\`.
3. Read `summary.md`, `hid.json` and `software.json`. Work out which devices are likely lighting / gaming devices (keyboards, mice, headsets, mice pads, coolers, fan hubs, LED controllers, motherboard RGB, graphics cards, RAM). Hints: HID interfaces with a vendor-defined usage page (0xFFxx) and feature/output reports are usually where lighting and settings are controlled; usage page 0x0059 is Windows "LampArray" (Dynamic Lighting).

## Step 2 — ask me about my devices
Ask me short questions, a few at a time, and write my answers into `report\notes.md` (replace the template). Cover:
- For each likely device you found: does it have lights? Exact model name (from the box, the label underneath, or the vendor app)? Wired, wireless dongle or Bluetooth?
- RGB parts inside the PC that USB can't see: RAM sticks with lights, graphics card lights, case fans, LED strips, CPU cooler — and which motherboard header (e.g. ARGB / JRAINBOW / ADD_GEN2) they are plugged into, and how many LEDs if known.
- Which app I use today for each (iCUE, G HUB, Synapse, Armoury Crate, MSI Center, RGB Fusion, SignalRGB, OpenRGB, the vendor's own app…), and which version if shown.
- What I would like Lightsmith to control: lights, DPI/pointer speed, buttons, polling rate, battery, headset/mic settings, fan speeds, temperatures.
- Anything that works badly today.
Also add a short section listing each device as: `VID:PID — model — has lights? — vendor app — what I want controlled`.

## Step 3 (optional, only if I say yes) — capture what the vendor app sends
This is the most useful data for adding a new device, but it needs two free tools and admin rights to install them. Explain this, and only continue if I agree:
1. I install **Wireshark** with the **USBPcap** component myself (from wireshark.org; tick USBPcap during setup, then reboot). Do not install it for me.
2. Pick ONE device and its vendor app. Start a capture in Wireshark on the USBPcap interface that has the device (help me find it by unplugging/replugging and watching which interface shows traffic).
3. **Warning to give me:** a USB capture can contain keystrokes from keyboards on the same USB controller. I must not type passwords or private text while capturing. Prefer capturing with only the mouse used.
4. In the vendor app, do one action at a time, waiting ~3 seconds between them, and tell you each action as I do it. Good actions: set all lights to pure red, then green, then blue, then white, then off; brightness 100% then 0%; each lighting effect once; DPI change; one button remap. Do **not** run firmware updates or "save to device memory" unless you tell me it's needed.
5. Write each action with the clock time into `report\captures\actions.md`. Stop the capture and save it as `report\captures\<device>-<vidpid>.pcapng`. Keep each capture under about two minutes. Repeat for other devices only if I want.
6. If the vendor app is not installed, skip this step — do not download vendor apps for me without asking.

## Step 4 — privacy check and zip
1. List every file in `report\` with its size.
2. Search all text files for my user name (`$env:USERNAME`), PC name (`$env:COMPUTERNAME`), email addresses, serial-looking strings and paths containing my user name; remove or replace them with `<redacted>`. Do not edit `.pcapng` files, but remind me what they contain.
3. Show me `summary.md` and `notes.md` and ask me to confirm the zip may be created.
4. Create the zip: `Compress-Archive -Path "$env:USERPROFILE\Desktop\lightsmith-report\report\*" -DestinationPath "$env:USERPROFILE\Desktop\lightsmith-device-report-$(Get-Date -Format yyyyMMdd).zip" -Force`
5. Tell me where the zip is and to send it to the person who gave me this prompt. Then you are done; do not upload it.

## The collector script (save as `lightsmith-device-report.ps1`, unchanged)

```powershell
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Lightsmith contributors
#
# Lightsmith device report: collects what Lightsmith needs to support your RGB / peripheral
# hardware and writes a zip to your Desktop.
#
# READ-ONLY. It never sends anything to a device, never changes settings, needs no admin rights
# and uploads nothing. HID devices are opened with zero access rights only to read their
# descriptor summary (report sizes, report IDs, usages). Serial numbers, your user name and your
# computer name are removed. Works in Windows PowerShell 5.1 and PowerShell 7.
#
# Usage:  powershell -NoProfile -ExecutionPolicy Bypass -File .\lightsmith-device-report.ps1
#         [-OutDir <folder>] [-NoZip]

[CmdletBinding()]
param(
    [string]$OutDir = [Environment]::GetFolderPath('Desktop'),
    [switch]$NoZip
)

$ErrorActionPreference = 'Continue'
$ProgressPreference = 'SilentlyContinue'
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$work = Join-Path ([IO.Path]::GetTempPath()) "lightsmith-device-report-$stamp"
New-Item -ItemType Directory -Force -Path $work | Out-Null

function Write-Step($msg) { Write-Host "  - $msg" }

# ---------------------------------------------------------------- redaction
$secrets = @($env:USERNAME, $env:COMPUTERNAME, $env:USERDOMAIN) | Where-Object { $_ -and $_.Length -ge 3 } | Select-Object -Unique
function Hide-Secrets([string]$s) {
    if (-not $s) { return $s }
    foreach ($x in $secrets) { $s = [regex]::Replace($s, [regex]::Escape($x), '<redacted>', 'IgnoreCase') }
    return $s
}
# Last segment of a USB/HID instance id is either a real serial (no '&') or an OS-generated
# location id (contains '&'). Real serials are replaced.
function Hide-InstanceSerial([string]$id) {
    if (-not $id) { return $id }
    $parts = $id -split '\\'
    if ($parts.Count -ge 3 -and $parts[-1] -notmatch '&') { $parts[-1] = '<serial>' }
    return ($parts -join '\')
}
function Get-IdPart([string]$id, [string]$key) {
    if ($id -match "$key`_([0-9A-Fa-f]{4})") { return $Matches[1].ToLower() } else { return $null }
}

# ---------------------------------------------------------------- HID helper (read-only)
$hidSource = @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;

public class LsReportItem { public string Type; public int ReportId; public string UsagePage; public string Usage; public string Kind; public int BitSize; public int Count; }
public class LsHidInfo {
    public bool Opened; public int OpenError;
    public string Vid, Pid, Version, UsagePage, Usage, Product, Manufacturer;
    public int InputLen, OutputLen, FeatureLen, LinkCollections;
    public List<LsReportItem> Reports = new List<LsReportItem>();
}
public static class LsHid {
    [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    static extern SafeFileHandle CreateFile(string name, uint access, uint share, IntPtr sa, uint disp, uint flags, IntPtr tmpl);
    [StructLayout(LayoutKind.Sequential)] struct ATTR { public int Size; public ushort Vid; public ushort Pid; public ushort Ver; }
    [StructLayout(LayoutKind.Sequential)] struct CAPS {
        public ushort Usage, UsagePage, InLen, OutLen, FeatLen;
        [MarshalAs(UnmanagedType.ByValArray, SizeConst = 17)] public ushort[] Reserved;
        public ushort Links, InBtn, InVal, InIdx, OutBtn, OutVal, OutIdx, FeatBtn, FeatVal, FeatIdx;
    }
    [DllImport("hid.dll")] static extern bool HidD_GetAttributes(SafeFileHandle h, ref ATTR a);
    [DllImport("hid.dll")] static extern bool HidD_GetPreparsedData(SafeFileHandle h, out IntPtr p);
    [DllImport("hid.dll")] static extern bool HidD_FreePreparsedData(IntPtr p);
    [DllImport("hid.dll")] static extern int HidP_GetCaps(IntPtr p, ref CAPS c);
    [DllImport("hid.dll")] static extern int HidP_GetButtonCaps(int type, byte[] caps, ref ushort len, IntPtr p);
    [DllImport("hid.dll")] static extern int HidP_GetValueCaps(int type, byte[] caps, ref ushort len, IntPtr p);
    [DllImport("hid.dll")] static extern bool HidD_GetProductString(SafeFileHandle h, byte[] buf, int len);
    [DllImport("hid.dll")] static extern bool HidD_GetManufacturerString(SafeFileHandle h, byte[] buf, int len);
    const int OK = 0x00110000;

    static string Str(byte[] b) { var s = System.Text.Encoding.Unicode.GetString(b); int z = s.IndexOf('\0'); return (z >= 0 ? s.Substring(0, z) : s).Trim(); }
    static string Hex(int v) { return "0x" + v.ToString("x4"); }

    static void Caps(LsHidInfo info, IntPtr pp, int type, string typeName, int nBtn, int nVal) {
        if (nBtn > 0) {
            ushort n = (ushort)nBtn; var buf = new byte[72 * n];
            if (HidP_GetButtonCaps(type, buf, ref n, pp) == OK)
                for (int i = 0; i < n; i++) {
                    int o = i * 72;
                    info.Reports.Add(new LsReportItem { Type = typeName, Kind = "buttons", ReportId = buf[o + 2],
                        UsagePage = Hex(BitConverter.ToUInt16(buf, o)), Usage = Hex(BitConverter.ToUInt16(buf, o + 56)),
                        BitSize = 1, Count = BitConverter.ToUInt16(buf, o + 16) });
                }
        }
        if (nVal > 0) {
            ushort n = (ushort)nVal; var buf = new byte[72 * n];
            if (HidP_GetValueCaps(type, buf, ref n, pp) == OK)
                for (int i = 0; i < n; i++) {
                    int o = i * 72;
                    info.Reports.Add(new LsReportItem { Type = typeName, Kind = "values", ReportId = buf[o + 2],
                        UsagePage = Hex(BitConverter.ToUInt16(buf, o)), Usage = Hex(BitConverter.ToUInt16(buf, o + 56)),
                        BitSize = BitConverter.ToUInt16(buf, o + 18), Count = BitConverter.ToUInt16(buf, o + 20) });
                }
        }
    }

    public static LsHidInfo Query(string path) {
        var info = new LsHidInfo();
        // access = 0: query only, no reading or writing of reports.
        using (var h = CreateFile(path, 0, 3, IntPtr.Zero, 3, 0, IntPtr.Zero)) {
            if (h.IsInvalid) { info.OpenError = Marshal.GetLastWin32Error(); return info; }
            info.Opened = true;
            var a = new ATTR(); a.Size = Marshal.SizeOf(typeof(ATTR));
            if (HidD_GetAttributes(h, ref a)) { info.Vid = a.Vid.ToString("x4"); info.Pid = a.Pid.ToString("x4"); info.Version = a.Ver.ToString("x4"); }
            var b = new byte[512];
            if (HidD_GetProductString(h, b, b.Length)) info.Product = Str(b);
            b = new byte[512];
            if (HidD_GetManufacturerString(h, b, b.Length)) info.Manufacturer = Str(b);
            IntPtr pp;
            if (HidD_GetPreparsedData(h, out pp)) {
                try {
                    var c = new CAPS();
                    if (HidP_GetCaps(pp, ref c) == OK) {
                        info.UsagePage = Hex(c.UsagePage); info.Usage = Hex(c.Usage);
                        info.InputLen = c.InLen; info.OutputLen = c.OutLen; info.FeatureLen = c.FeatLen; info.LinkCollections = c.Links;
                        Caps(info, pp, 0, "input", c.InBtn, c.InVal);
                        Caps(info, pp, 1, "output", c.OutBtn, c.OutVal);
                        Caps(info, pp, 2, "feature", c.FeatBtn, c.FeatVal);
                    }
                } finally { HidD_FreePreparsedData(pp); }
            }
        }
        return info;
    }
}
'@
try { Add-Type -TypeDefinition $hidSource -Language CSharp -ErrorAction Stop } catch { Write-Warning "HID helper failed to compile: $_" }

$vendorNames = @{
    '046d' = 'Logitech'; '1532' = 'Razer'; '1b1c' = 'Corsair'; '1038' = 'SteelSeries'; '0951' = 'HyperX (Kingston)'; '03f0' = 'HP / HyperX'
    '0b05' = 'ASUS'; '1462' = 'MSI'; '0db0' = 'MSI'; '1044' = 'Gigabyte'; '048d' = 'ITE (motherboard / keyboard RGB)'; '26ce' = 'ASRock'
    '1e71' = 'NZXT'; '0cf2' = 'Lian Li / ENE'; '264a' = 'Thermaltake'; '2516' = 'Cooler Master'; '320f' = 'Glorious / Evision'
    '31e3' = 'Wooting'; '1e7d' = 'Roccat / Turtle Beach'; '258a' = 'Sinowealth (many generic mice/keyboards)'; '3554' = 'Compx (generic 2.4G)'
    '093a' = 'Pixart (generic mice)'; '04d9' = 'Holtek (generic keyboards)'; '0c45' = 'Microdia / SONiX (generic keyboards)'
    '05ac' = 'Apple'; '045e' = 'Microsoft'; '10de' = 'NVIDIA'; '1002' = 'AMD'; '8086' = 'Intel'; '2109' = 'VIA (USB hub)'; '05e3' = 'Genesys (USB hub)'
}

Write-Host ""
Write-Host "Lightsmith device report (read-only)"

# ---------------------------------------------------------------- 1. system
Write-Step "PC: motherboard, graphics, memory, processor"
$cs = Get-CimInstance Win32_ComputerSystem -ErrorAction SilentlyContinue
$bb = Get-CimInstance Win32_BaseBoard -ErrorAction SilentlyContinue
$bios = Get-CimInstance Win32_BIOS -ErrorAction SilentlyContinue
$os = Get-CimInstance Win32_OperatingSystem -ErrorAction SilentlyContinue
$system = [ordered]@{
    report_version = 1
    created = (Get-Date).ToString('s')
    os = [ordered]@{ caption = $os.Caption; version = $os.Version; build = $os.BuildNumber; arch = $os.OSArchitecture }
    pc = [ordered]@{ manufacturer = $cs.Manufacturer; model = $cs.Model }
    motherboard = [ordered]@{ manufacturer = $bb.Manufacturer; product = $bb.Product; version = $bb.Version }
    bios = [ordered]@{ vendor = $bios.Manufacturer; version = $bios.SMBIOSBIOSVersion; date = if ($bios.ReleaseDate) { $bios.ReleaseDate.ToString('yyyy-MM-dd') } else { $null } }
    processor = @(Get-CimInstance Win32_Processor -ErrorAction SilentlyContinue | ForEach-Object { $_.Name.Trim() })
    graphics = @(Get-CimInstance Win32_VideoController -ErrorAction SilentlyContinue | ForEach-Object {
        [ordered]@{ name = $_.Name; driver_version = $_.DriverVersion; pci_id = (Hide-InstanceSerial $_.PNPDeviceID) } })
    memory = @(Get-CimInstance Win32_PhysicalMemory -ErrorAction SilentlyContinue | ForEach-Object {
        [ordered]@{ slot = $_.DeviceLocator; manufacturer = $_.Manufacturer; part_number = ("$($_.PartNumber)").Trim(); speed_mts = $(if ($_.ConfiguredClockSpeed) { $_.ConfiguredClockSpeed } else { $_.Speed }); size_gb = [math]::Round($_.Capacity / 1GB) } })
    fans_reported_by_windows = @(Get-CimInstance Win32_Fan -ErrorAction SilentlyContinue | ForEach-Object { $_.Name })
}
try {
    $dl = Get-ItemProperty -Path 'HKCU:\Software\Microsoft\Lighting' -ErrorAction Stop
    $system.windows_dynamic_lighting = [ordered]@{ ambient_lighting_enabled = $dl.AmbientLightingEnabled; controlled_by_foreground_app = $dl.ControlledByForegroundApp }
} catch { $system.windows_dynamic_lighting = 'not configured' }

# ---------------------------------------------------------------- 2. USB / HID devices (PnP)
Write-Step "USB and HID devices"
$pnp = @(Get-PnpDevice -PresentOnly -ErrorAction SilentlyContinue | Where-Object { $_.InstanceId -match '^(USB|HID|USBSTOR|BTHENUM|BTHLE|SWD\\LAMPARRAY)' -or $_.Class -in 'HIDClass','Keyboard','Mouse','USB','AudioEndpoint','MEDIA','Bluetooth' })
$devices = foreach ($d in $pnp) {
    $vid = Get-IdPart $d.InstanceId 'VID'; $pid_ = Get-IdPart $d.InstanceId 'PID'
    $mi = if ($d.InstanceId -match 'MI_([0-9A-Fa-f]{2})') { $Matches[1] } else { $null }
    $col = if ($d.InstanceId -match 'Col([0-9A-Fa-f]{2})') { $Matches[1] } else { $null }
    $svc = $null; $drv = $null
    try { $svc = (Get-PnpDeviceProperty -InstanceId $d.InstanceId -KeyName 'DEVPKEY_Device_Service' -ErrorAction Stop).Data } catch {}
    try { $drv = (Get-PnpDeviceProperty -InstanceId $d.InstanceId -KeyName 'DEVPKEY_Device_DriverProvider' -ErrorAction Stop).Data } catch {}
    [ordered]@{
        name = $d.FriendlyName; class = $d.Class; status = "$($d.Status)"
        vid = $vid; pid = $pid_; interface = $mi; collection = $col
        vendor_guess = if ($vid) { $vendorNames[$vid] } else { $null }
        manufacturer = $d.Manufacturer; service = $svc; driver_provider = $drv
        instance_id = (Hide-InstanceSerial $d.InstanceId)
    }
}

# ---------------------------------------------------------------- 3. HID descriptor summaries
Write-Step "HID descriptor summaries (report sizes and IDs)"
$hidGuid = '{4d1e55b2-f16f-11cf-88cb-001111000030}'
$hid = foreach ($d in ($pnp | Where-Object { $_.InstanceId -like 'HID\*' })) {
    $path = '\\?\' + ($d.InstanceId -replace '\\', '#') + '#' + $hidGuid
    $info = $null
    if ('LsHid' -as [type]) { try { $info = [LsHid]::Query($path) } catch {} }
    $entry = [ordered]@{
        name = $d.FriendlyName; instance_id = (Hide-InstanceSerial $d.InstanceId)
        vid = Get-IdPart $d.InstanceId 'VID'; pid = Get-IdPart $d.InstanceId 'PID'
    }
    if ($info -and $info.Opened) {
        $entry.product_string = $info.Product; $entry.manufacturer_string = $info.Manufacturer; $entry.version = $info.Version
        $entry.usage_page = $info.UsagePage; $entry.usage = $info.Usage
        $entry.input_report_bytes = $info.InputLen; $entry.output_report_bytes = $info.OutputLen; $entry.feature_report_bytes = $info.FeatureLen
        $entry.link_collections = $info.LinkCollections
        $entry.vendor_defined = ($info.UsagePage -match '^0xff')
        $entry.lamparray = ($info.UsagePage -eq '0x0059')
        $entry.reports = @($info.Reports | ForEach-Object { [ordered]@{ type = $_.Type; report_id = $_.ReportId; kind = $_.Kind; usage_page = $_.UsagePage; usage = $_.Usage; bit_size = $_.BitSize; count = $_.Count } })
    } elseif ($info) { $entry.note = "could not open (Windows error $($info.OpenError)); normal for some keyboards and mice" }
    $entry
}

# ---------------------------------------------------------------- 4. RGB / peripheral software
Write-Step "Installed lighting and peripheral software"
$pattern = '\b(G ?HUB|lghub|RazerCentral|Logitech|Synapse|Razer|iCUE|Corsair|Armoury|Aura|MSI Center|Mystic Light|Dragon Center|RGB Fusion|Gigabyte Control|GCC|SteelSeries|NGENUITY|HyperX|Wootility|OpenRGB|SignalRGB|NZXT|L-Connect|Lian Li|Thermaltake|TT RGB|Cooler Master|MasterPlus|Polychrome|ASRock|Glorious|Roccat|Swarm|Turtle Beach|Asus|ROG|Alienware|AlienFX|Dynamic Lighting|Elgato|Nanoleaf|Govee|Philips Hue|WLED|Fan Control|HWiNFO|Afterburner|Wallpaper Engine|Aula|Redragon|Ajazz|Royal Kludge|Keychron|VIA Configurator|Attack Shark|Darmoshark|Zowie|Pulsar|Lamzu|Finalmouse|Endgame)\b'
$uninstallKeys = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*','HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*','HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*'
$software = @(Get-ItemProperty $uninstallKeys -ErrorAction SilentlyContinue | Where-Object { $_.DisplayName -and ($_.DisplayName -match $pattern -or $_.Publisher -match $pattern) } |
    Sort-Object DisplayName -Unique | ForEach-Object { [ordered]@{ name = $_.DisplayName; version = $_.DisplayVersion; publisher = $_.Publisher } })
$appx = @(Get-AppxPackage -ErrorAction SilentlyContinue | Where-Object { $_.Name -match $pattern } | ForEach-Object { [ordered]@{ name = $_.Name; version = "$($_.Version)" } })
$services = @(Get-Service -ErrorAction SilentlyContinue | Where-Object { $_.DisplayName -match $pattern -or $_.Name -match $pattern } | ForEach-Object { [ordered]@{ name = $_.Name; display_name = $_.DisplayName; status = "$($_.Status)" } })
$procs = @(Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.ProcessName -match ($pattern -replace ' ', '') -or $_.Description -match $pattern } | Select-Object -ExpandProperty ProcessName -Unique)
$sw = [ordered]@{ installed = $software; store_apps = $appx; services = $services; running_processes = $procs }

# ---------------------------------------------------------------- 5. write files
Write-Step "Writing files"
function Save-Json($obj, $name) { Hide-Secrets ($obj | ConvertTo-Json -Depth 8) | Set-Content -Path (Join-Path $work $name) -Encoding UTF8 }
Save-Json $system 'system.json'
Save-Json @($devices) 'devices.json'
Save-Json @($hid) 'hid.json'
Save-Json $sw 'software.json'

# Human-readable summary: one line per physical USB device (grouped by VID:PID).
$groups = @($devices | Where-Object { $_.vid -and $_.pid } | Group-Object { "$($_.vid):$($_.pid)" })
$lines = New-Object System.Collections.Generic.List[string]
$lines.Add('# Lightsmith device report')
$lines.Add('')
$lines.Add("Created $((Get-Date).ToString('yyyy-MM-dd HH:mm')). Read-only scan; serial numbers, user name and PC name removed.")
$lines.Add('')
$lines.Add('## This PC')
$lines.Add("- Windows: $($os.Caption) build $($os.BuildNumber)")
$lines.Add("- Motherboard: $($bb.Manufacturer) $($bb.Product) (BIOS $($bios.SMBIOSBIOSVersion))")
foreach ($g in $system.graphics) { $lines.Add("- Graphics: $($g.name) [$(($g.pci_id -split '\\')[1])]") }
foreach ($m in $system.memory) { $lines.Add("- Memory: $($m.manufacturer) $($m.part_number) $($m.size_gb) GB @ $($m.speed_mts) MT/s ($($m.slot))") }
$lines.Add('')
$lines.Add('## USB / HID devices')
$lines.Add('')
$lines.Add('| VID:PID | Name(s) | Vendor guess | Vendor-specific HID? | LampArray? |')
$lines.Add('|---|---|---|---|---|')
foreach ($g in $groups) {
    $names = ($g.Group | ForEach-Object { $_.name } | Where-Object { $_ } | Select-Object -Unique) -join '; '
    $h = @($hid | Where-Object { "$($_.vid):$($_.pid)" -eq $g.Name })
    $vendorPages = ($h | Where-Object { $_.vendor_defined } | ForEach-Object { $_.usage_page } | Select-Object -Unique) -join ', '
    $lamp = if ($h | Where-Object { $_.lamparray }) { 'yes' } else { '' }
    $lines.Add("| $($g.Name) | $(Hide-Secrets $names) | $($g.Group[0].vendor_guess) | $vendorPages | $lamp |")
}
$lines.Add('')
$lines.Add('## Lighting / peripheral software')
if ($software.Count -eq 0 -and $appx.Count -eq 0) { $lines.Add('- none found') }
foreach ($s in $software) { $lines.Add("- $($s.name) $($s.version)") }
foreach ($s in $appx) { $lines.Add("- $($s.name) $($s.version) (Store)") }
$lines.Add('')
$lines.Add('## About your devices (please fill in)')
$lines.Add('See notes.md.')
Hide-Secrets ($lines -join "`r`n") | Set-Content -Path (Join-Path $work 'summary.md') -Encoding UTF8

$notes = Join-Path $work 'notes.md'
if (-not (Test-Path $notes)) {
@'
# About my devices

Fill this in (or let your AI assistant fill it in with you). Plain words are fine.

- Which devices have lights (RGB)? Exact model names if you know them:
- Which app do you use today to control them (e.g. iCUE, G HUB, Synapse, Armoury Crate)?
- What do you want Lightsmith to control (lights, DPI, buttons, fan speeds, headset settings...)?
- Anything plugged into the motherboard's RGB / ARGB headers (fans, strips, cooler)? How many LEDs if known?
- Anything that does NOT work well today?
'@ | Set-Content -Path $notes -Encoding UTF8
}

# Final scrub over everything written.
Get-ChildItem $work -File | ForEach-Object { $t = Get-Content $_.FullName -Raw; Set-Content $_.FullName -Value (Hide-Secrets $t) -Encoding UTF8 }

if ($NoZip) {
    Write-Host ""; Write-Host "Done. Files are in: $work"; return
}
$zip = Join-Path $OutDir "lightsmith-device-report-$stamp.zip"
Compress-Archive -Path (Join-Path $work '*') -DestinationPath $zip -Force
Write-Host ""
Write-Host "Done. Report saved to:"
Write-Host "  $zip"
Write-Host "Unzipped copy (to review or edit notes.md): $work"

```
