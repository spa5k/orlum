// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Collections.Specialized;
using System.ComponentModel;
using System.Globalization;
using Orlum.App.Controls;
using Orlum.App.Services;
using Orlum.Client;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Navigation;
using Windows.ApplicationModel.DataTransfer;

namespace Orlum.App.Views;

/// <summary>
/// Add a device / Help page (task 4.9, design D4): lets the user rescan for devices (<c>devices.rescan</c>),
/// lists devices Orlum sees but cannot control yet with their hints, shows conflicts from
/// <c>diagnostics.conflicts</c>, explains what to do when a device is not listed (with copyable
/// <c>orlum support …</c> commands when the CLI is installed, else a link to the guide — never running any
/// command itself), and offers plain-language troubleshooting.
/// </summary>
public sealed partial class AddDevicePage : ShellPage
{
    private const double TwoColumnBreakWidth = 640.0;

    private static readonly (string Label, string Command)[] SupportCommands =
    [
        ("1. List connected USB devices (read-only)", "orlum support enumerate"),
        ("2. Start a support session (use VID and PID from step 1)", "orlum support session start --vid <vid> --pid <pid> --name my-device"),
        ("3. Build a redacted bundle", "orlum support bundle"),
        ("4. Inspect every file in the bundle", "orlum support review"),
        ("5. Approve the bundle after reviewing it", "orlum support review --approve"),
        ("6. Create a GitHub device-request draft", "orlum support report --template device-request"),
    ];

    private static readonly (string Glyph, string Title, string Body)[] TroubleshootingItems =
    [
        (
            "\uE7F4",
            "The lights show the wrong colours",
            "Open Cooling & lights and check the number of lights on each strip. If the count is too high or too low, colours and effects won't line up."
        ),
        (
            "\uE701",
            "A wireless device keeps dropping out",
            "Move its receiver closer, ideally to a port on the front of your PC, and check the battery level on the device's page."
        ),
        (
            Glyphs.Warning,
            "Another app keeps taking over my lights",
            "Close vendor lighting apps (including in the notification area) and check Windows Dynamic Lighting under Windows Settings."
        ),
        (
            Glyphs.Power,
            "The lights stay on when I leave",
            "Turn off the Lights switch on Home, or pick a Lights off scene from the sidebar or notification area."
        ),
    ];

    private readonly HashSet<DeviceItem> _watchedDevices = [];
    private ConflictsResult? _conflicts;
    private string? _conflictsError;
    private bool _conflictsUnsupported;
    private bool _conflictsLoaded;
    private bool _isScanning;
    private bool _isCheckingConflicts;
    private string? _lastRescanMessage;
    private int _troubleshootingCols = -1;

    public AddDevicePage()
    {
        InitializeComponent();
        ScanGrid.SizeChanged += OnScanGridSizeChanged;
        TroubleshootingGrid.SizeChanged += (_, e) => LayoutTroubleshooting(e.NewSize.Width);
        ActualThemeChanged += (_, _) =>
        {
            UpdateScanHeader();
            RebuildConflictsUi();
            BuildNotListedSteps();
            BuildTroubleshootingCards();
        };
        BuildNotListedSteps();
        BuildTroubleshootingCards();
    }

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        PageLayout.RegisterSection("scan", "Look for devices", ScanCard);
        PageLayout.RegisterSection("uncontrollable", "Needs attention", AttentionSection);
        PageLayout.RegisterSection("conflicts", "Other apps getting in the way", ConflictsSection);
        PageLayout.RegisterSection("devices", "Ready to use", ReadySection);
        PageLayout.RegisterSection("not-listed", "My device isn't listed", NotListedSection);
        PageLayout.RegisterSection("troubleshooting", "Troubleshooting", TroubleshootingSection);

        App.Store.Devices.CollectionChanged += OnDevicesChanged;
        App.Store.Refreshed += OnStoreRefreshed;
        App.Properties.DescriptorsChanged += OnDescriptorsChanged;
        App.Capabilities.Changed += OnCapabilitiesChanged;

        RebuildDeviceLists();
        LoadConflictsAsync().SafeFireAndForget("LoadConflicts");
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        base.OnNavigatedFrom(e);
        App.Store.Devices.CollectionChanged -= OnDevicesChanged;
        App.Store.Refreshed -= OnStoreRefreshed;
        App.Properties.DescriptorsChanged -= OnDescriptorsChanged;
        App.Capabilities.Changed -= OnCapabilitiesChanged;
        DetachWatchedDevices();
    }

    public override bool NavigateToSection(string section)
    {
        if (string.Equals(section, "not-listed", StringComparison.OrdinalIgnoreCase))
        {
            NotListedExpander.IsExpanded = true;
        }
        return base.NavigateToSection(section);
    }

    // ------------------------------------------------------------------ responsive scan header

    private void OnScanGridSizeChanged(object sender, SizeChangedEventArgs e)
    {
        var stack = e.NewSize.Width < 520;
        Grid.SetRow(LookAgainButton, stack ? 1 : 0);
        Grid.SetColumn(LookAgainButton, stack ? 1 : 2);
        LookAgainButton.HorizontalAlignment = stack ? HorizontalAlignment.Left : HorizontalAlignment.Right;
    }

    // ------------------------------------------------------------------ store events

    private void OnDevicesChanged(object? sender, NotifyCollectionChangedEventArgs e) => RebuildDeviceLists();

    private void OnStoreRefreshed(object? sender, EventArgs e)
    {
        RebuildDeviceLists();
        LoadConflictsAsync().SafeFireAndForget("LoadConflicts");
    }

    private void OnDescriptorsChanged(object? sender, string deviceId) => RebuildDeviceLists();

    private void OnCapabilitiesChanged(object? sender, EventArgs e)
    {
        RebuildDeviceLists();
        LoadConflictsAsync().SafeFireAndForget("LoadConflicts");
    }

    private void OnWatchedDeviceChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName is nameof(DeviceItem.Summary))
        {
            RebuildDeviceLists();
        }
    }

    private void SyncWatchedDevices(IReadOnlyList<DeviceItem> devices)
    {
        var current = devices.ToHashSet();
        foreach (var gone in _watchedDevices.Where(d => !current.Contains(d)).ToList())
        {
            gone.PropertyChanged -= OnWatchedDeviceChanged;
            _watchedDevices.Remove(gone);
        }
        foreach (var added in current.Where(d => _watchedDevices.Add(d)))
        {
            added.PropertyChanged += OnWatchedDeviceChanged;
        }
    }

    private void DetachWatchedDevices()
    {
        foreach (var d in _watchedDevices)
        {
            d.PropertyChanged -= OnWatchedDeviceChanged;
        }
        _watchedDevices.Clear();
    }

    // ------------------------------------------------------------------ Look again (devices.rescan)

    private async void OnLookAgainClicked(object sender, RoutedEventArgs e)
    {
        if (_isScanning)
        {
            return;
        }
        _isScanning = true;
        _lastRescanMessage = null;
        UpdateScanHeader();

        try
        {
            var client = App.Connection.RequireClient();
            var result = await client.RescanAsync();
            await App.Store.RefreshAsync();
            await LoadConflictsAsync();

            _lastRescanMessage = DescribeRescanResult(result, App.Store.Devices.Count);
            App.Shell.Announce(_lastRescanMessage);
        }
        catch (OrlumException ex)
        {
            App.Shell.ShowError("Couldn't look for devices", ex);
        }
        catch (Exception ex)
        {
            AppLog.Error("Looking for devices", ex);
            App.Shell.ShowMessage(InfoBarSeverity.Error, "Couldn't look for devices", ex.Message);
        }
        finally
        {
            _isScanning = false;
            RebuildDeviceLists();
        }
    }

    private static string DescribeRescanResult(DevicesRescanResult result, int totalDevices)
    {
        var parts = new List<string>();
        if (result.Added.Count > 0)
        {
            parts.Add(result.Added.Count == 1 ? "found 1 new device" : $"found {result.Added.Count} new devices");
        }
        if (result.Opening.Count > 0)
        {
            parts.Add(result.Opening.Count == 1 ? "1 device is still starting up" : $"{result.Opening.Count} devices are still starting up");
        }
        if (result.Removed.Count > 0)
        {
            parts.Add(result.Removed.Count == 1 ? "1 device is no longer connected" : $"{result.Removed.Count} devices are no longer connected");
        }
        if (parts.Count == 0)
        {
            return totalDevices == 0
                ? "Looked again — no devices were found."
                : "Looked again — no new devices were found.";
        }
        var joined = string.Join(", ", parts);
        return $"Looked again — {joined}.";
    }

    // ------------------------------------------------------------------ device lists (attention vs ready)

    private void RebuildDeviceLists()
    {
        var devices = App.Store.Devices.ToList();
        SyncWatchedDevices(devices);

        var attention = new List<(DeviceItem Device, DevicePagePlan Plan)>();
        var ready = new List<DeviceItem>();

        foreach (var d in devices)
        {
            var plan = DeviceSectionPlanner.Plan(
                d.Summary,
                App.Capabilities.HasProperties,
                App.Properties.GetValues(d.Id),
                App.Properties.GetUnavailable(d.Id));

            // A sleeping wireless device needs no attention.
            if ((d.Status != DeviceStatus.Ok && !DeviceWording.IsAsleep(d.Status, d.Kind, d.Id))
                || (d.Status == DeviceStatus.Ok && plan.Mode != DevicePageMode.Controls))
            {
                attention.Add((d, plan));
            }
            else
            {
                ready.Add(d);
            }
        }

        AttentionGroup.Items.Clear();
        foreach (var (d, plan) in attention)
        {
            AttentionGroup.Items.Add(BuildAttentionRow(d, plan));
        }
        AttentionSection.Visibility = attention.Count > 0 ? Visibility.Visible : Visibility.Collapsed;

        ReadyGroup.Items.Clear();
        foreach (var d in ready)
        {
            ReadyGroup.Items.Add(BuildReadyRow(d));
        }
        ReadySection.Visibility = ready.Count > 0 ? Visibility.Visible : Visibility.Collapsed;

        UpdateScanHeader(devices.Count, attention.Count);
    }

    private void UpdateScanHeader(int? totalCount = null, int? attentionCount = null)
    {
        var total = totalCount ?? App.Store.Devices.Count;
        var needAttention = attentionCount ?? AttentionGroup.Items.Count;

        LookAgainButton.IsEnabled = !_isScanning && App.Connection.IsConnected;
        LookAgainButton.Content = _isScanning ? "Looking…" : "Look again";
        ScanSpinner.IsActive = _isScanning && PreviewTimer.AnimationsEnabled;
        ScanSpinner.Visibility = _isScanning ? Visibility.Visible : Visibility.Collapsed;
        ScanStatusIcon.Visibility = _isScanning ? Visibility.Collapsed : Visibility.Visible;

        if (_isScanning)
        {
            ScanTitle.Text = "Looking for devices…";
            ScanSummary.Text = "Checking USB, wireless receivers and the inside of this PC.";
            return;
        }

        var hasConflict = HasActiveConflict();
        if (total == 0)
        {
            ScanTitle.Text = "No devices found yet";
            ScanSummary.Text = _lastRescanMessage ?? "Plug your device in and select \"Look again\".";
            ScanStatusIcon.Glyph = Glyphs.Info;
            ScanStatusIcon.Foreground = ThemeBrushes.Resolve(this, Res.Brush.AccentText);
        }
        else if (needAttention > 0 || hasConflict)
        {
            ScanTitle.Text = total == 1 ? "Found 1 device" : $"Found {total} devices";
            var notes = new List<string>();
            if (_lastRescanMessage is not null)
            {
                notes.Add(_lastRescanMessage);
            }
            if (needAttention > 0)
            {
                notes.Add(needAttention == 1 ? "1 device needs attention below." : $"{needAttention} devices need attention below.");
            }
            if (hasConflict)
            {
                notes.Add("Another lighting app or Windows setting may be getting in the way.");
            }
            ScanSummary.Text = string.Join(" ", notes);
            ScanStatusIcon.Glyph = Glyphs.Warning;
            ScanStatusIcon.Foreground = ThemeBrushes.Resolve(this, Res.Brush.Warn);
        }
        else
        {
            ScanTitle.Text = total == 1 ? "Found 1 device" : $"Found {total} devices";
            ScanSummary.Text = _lastRescanMessage is not null
                ? $"{_lastRescanMessage} Everything connected is ready to use."
                : "Everything connected is ready to use.";
            ScanStatusIcon.Glyph = Glyphs.Check;
            ScanStatusIcon.Foreground = ThemeBrushes.Resolve(this, Res.Brush.Good);
        }
    }

    private SettingsRow BuildAttentionRow(DeviceItem d, DevicePagePlan plan)
    {
        var isCantControl = d.Status == DeviceStatus.Ok && plan.Mode == DevicePageMode.CantControlYet;
        var statusText = isCantControl ? "Can't control yet" : DeviceNotice.StatusWords(d.Status, d.Kind, d.Id);
        var statusKind = isCantControl ? StatusKind.Neutral : DeviceNotice.StatusKindFor(d.Status);

        var pres = plan.EmptyOrStatusState ?? DeviceSectionPlanner.StatusPresentation(d.Status, d.Hint, d.Kind, d.Id);
        var descParts = new List<string>();
        if (!string.IsNullOrWhiteSpace(d.Vendor) && !d.Name.Contains(d.Vendor, StringComparison.OrdinalIgnoreCase))
        {
            descParts.Add(d.Vendor);
        }
        descParts.Add(pres.Message);
        if (!string.IsNullOrWhiteSpace(d.Hint))
        {
            descParts.Add(d.Hint!);
        }

        var open = new Button { Content = "Open", VerticalAlignment = VerticalAlignment.Center };
        AutomationProperties.SetName(open, $"Open {d.Name}");
        open.Click += (_, _) => App.Shell.OpenDevice(d);

        var right = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 12, VerticalAlignment = VerticalAlignment.Center };
        right.Children.Add(new StatusPill { Text = statusText, Kind = statusKind });
        right.Children.Add(open);

        return new SettingsRow
        {
            Header = d.Name,
            Description = string.Join(" ", descParts),
            Glyph = NavigationModel.KindGlyph(d.Kind),
            Content = right,
            StackBelowWidth = 560,
        };
    }

    private SettingsRow BuildReadyRow(DeviceItem d)
    {
        var kindTitle = NavigationModel.KindTitle(d.Kind);
        var descParts = new List<string> { kindTitle };
        if (!string.IsNullOrWhiteSpace(d.Vendor) && !d.Name.Contains(d.Vendor, StringComparison.OrdinalIgnoreCase))
        {
            descParts.Add(d.Vendor);
        }
        if (App.Capabilities.HasProperties
            && App.Properties.GetEntry(d.Id, PropertyIds.ConnectionType) is { HasValue: true } conn)
        {
            descParts.Add(conn.DisplayValue);
        }

        var open = new Button { Content = "Open", VerticalAlignment = VerticalAlignment.Center };
        AutomationProperties.SetName(open, $"Open {d.Name}");
        open.Click += (_, _) => App.Shell.OpenDevice(d);

        var right = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 12, VerticalAlignment = VerticalAlignment.Center };
        right.Children.Add(new StatusPill { Text = "Ready", Kind = StatusKind.Good });
        right.Children.Add(open);

        return new SettingsRow
        {
            Header = d.Name,
            Description = string.Join(" · ", descParts),
            Glyph = NavigationModel.KindGlyph(d.Kind),
            Content = right,
            StackBelowWidth = 520,
        };
    }

    // ------------------------------------------------------------------ conflicts (diagnostics.conflicts)

    private void OnCheckConflictsClicked(object sender, RoutedEventArgs e) => LoadConflictsAsync(announce: true).SafeFireAndForget("LoadConflicts");

    private async Task LoadConflictsAsync(bool announce = false)
    {
        if (_isCheckingConflicts)
        {
            return;
        }
        if (!App.Capabilities.Has(Capabilities.DiagnosticsConflicts))
        {
            _conflictsUnsupported = true;
            _conflictsError = null;
            _conflicts = null;
            _conflictsLoaded = true;
            RebuildConflictsUi();
            UpdateScanHeader();
            return;
        }
        if (App.Connection.Client is not { IsConnected: true } client)
        {
            return;
        }

        _isCheckingConflicts = true;
        CheckConflictsButton.IsEnabled = false;
        CheckConflictsButton.Content = "Checking…";
        try
        {
            _conflicts = await client.GetConflictsAsync(NavigationToken);
            _conflictsUnsupported = false;
            _conflictsError = null;
            _conflictsLoaded = true;
            if (announce)
            {
                App.Shell.Announce(HasActiveConflict()
                    ? "Conflict check finished. Conflicting software or settings were found."
                    : "Conflict check finished. No conflicts were found.");
            }
        }
        catch (OrlumException ex) when (ex.Code == ErrorCodes.Unsupported)
        {
            _conflictsUnsupported = true;
            _conflictsError = null;
            _conflicts = null;
            _conflictsLoaded = true;
        }
        catch (OrlumException ex)
        {
            _conflictsUnsupported = false;
            _conflictsError = string.IsNullOrWhiteSpace(ex.Hint) ? ex.Message : $"{ex.Message}\n{ex.Hint}";
            _conflicts = null;
            _conflictsLoaded = true;
        }
        finally
        {
            _isCheckingConflicts = false;
            CheckConflictsButton.IsEnabled = App.Connection.IsConnected;
            CheckConflictsButton.Content = "Check again";
            RebuildConflictsUi();
            UpdateScanHeader();
        }
    }

    private bool HasActiveConflict()
    {
        if (_conflicts is null)
        {
            return false;
        }
        if (_conflicts.Software is { Count: > 0 })
        {
            return true;
        }
        if (_conflicts.DynamicLighting is { State: var st }
            && string.Equals(st, "enabled", StringComparison.OrdinalIgnoreCase))
        {
            return true;
        }
        if (_conflicts.Software is null && _conflicts.DynamicLighting is null && _conflicts.Conflicts.Count > 0)
        {
            return true;
        }
        return false;
    }

    private void RebuildConflictsUi()
    {
        ConflictsBody.Children.Clear();
        var res = Application.Current.Resources;

        if (!_conflictsLoaded)
        {
            ConflictsBody.Children.Add(new Card
            {
                Content = new TextBlock
                {
                    Text = "Checking for other lighting apps…",
                    Style = (Style)res[Res.TextStyle.Label],
                },
            });
            return;
        }

        if (_conflictsUnsupported)
        {
            ConflictsBody.Children.Add(new Card
            {
                Content = new TextBlock
                {
                    Text = "This version of the Orlum service doesn't check for conflicting apps.",
                    Style = (Style)res[Res.TextStyle.Label],
                },
            });
            return;
        }

        if (_conflictsError is not null)
        {
            ConflictsBody.Children.Add(new InfoBar
            {
                Severity = InfoBarSeverity.Warning,
                IsOpen = true,
                IsClosable = false,
                Title = "Couldn't check for conflicting apps",
                Message = _conflictsError,
            });
            return;
        }

        var c = _conflicts;
        if (c is null)
        {
            return;
        }

        if (!string.IsNullOrWhiteSpace(c.Hint))
        {
            ConflictsBody.Children.Add(new InfoBar
            {
                Severity = InfoBarSeverity.Informational,
                IsOpen = true,
                IsClosable = false,
                Title = "Note",
                Message = c.Hint,
            });
        }

        var rows = new List<FrameworkElement>();
        var hasDetailed = c.Software is not null || c.DynamicLighting is not null;
        if (hasDetailed)
        {
            if (c.Software is { Count: > 0 } software)
            {
                foreach (var sw in software)
                {
                    rows.Add(BuildSoftwareConflictRow(sw));
                }
            }
            if (c.DynamicLighting is { } dl && string.Equals(dl.State, "enabled", StringComparison.OrdinalIgnoreCase))
            {
                rows.Add(BuildDynamicLightingRow(dl));
            }
        }
        else
        {
            foreach (var entry in c.Conflicts)
            {
                rows.Add(BuildBaseConflictRow(entry));
            }
        }

        if (rows.Count == 0)
        {
            var icon = new FontIcon
            {
                Glyph = Glyphs.Check,
                FontSize = 18,
                Foreground = ThemeBrushes.Resolve(this, Res.Brush.Good),
                VerticalAlignment = VerticalAlignment.Center,
            };
            AutomationProperties.SetAccessibilityView(icon, AccessibilityView.Raw);

            var dlOff = c.DynamicLighting is { State: var s } && string.Equals(s, "disabled", StringComparison.OrdinalIgnoreCase);
            var text = new StackPanel { Spacing = 2, VerticalAlignment = VerticalAlignment.Center };
            text.Children.Add(new TextBlock
            {
                Text = "No conflicting apps detected",
                Style = (Style)res[Res.TextStyle.BodyStrong],
            });
            text.Children.Add(new TextBlock
            {
                Text = dlOff
                    ? "No other lighting apps are running, and Windows Dynamic Lighting is turned off."
                    : "No other lighting apps were found running on this PC.",
                Style = (Style)res[Res.TextStyle.Caption],
            });

            var row = new Grid { ColumnSpacing = 12 };
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            row.Children.Add(icon);
            Grid.SetColumn(text, 1);
            row.Children.Add(text);

            var card = new Card { Content = row };
            AutomationProperties.SetName(card, "No conflicting apps detected");
            ConflictsBody.Children.Add(card);
            return;
        }

        var group = new SettingsGroup();
        AutomationProperties.SetName(group, "Conflicting apps");
        foreach (var r in rows)
        {
            group.Items.Add(r);
        }
        ConflictsBody.Children.Add(group);
    }

    private SettingsRow BuildSoftwareConflictRow(SoftwareConflict sw)
    {
        var name = string.IsNullOrWhiteSpace(sw.Name) ? sw.Id : sw.Name;
        var parts = new List<string>
        {
            $"Close {name} (including in the notification area) so Orlum can control those devices.",
        };
        if (!string.IsNullOrWhiteSpace(sw.Hint) && !sw.Hint.Contains("Quit", StringComparison.OrdinalIgnoreCase))
        {
            parts.Add(sw.Hint!);
        }
        if (sw.AffectedDevices.Count > 0)
        {
            var names = sw.AffectedDevices.Select(id => App.Store.FindDevice(id)?.Name ?? id);
            parts.Add($"Affects: {string.Join(", ", names)}.");
        }
        var details = new List<string>();
        if (sw.Processes.Count > 0)
        {
            details.Add($"Running: {string.Join(", ", sw.Processes)}");
        }
        if (sw.Services.Count > 0)
        {
            details.Add($"Service: {string.Join(", ", sw.Services)}");
        }
        if (details.Count > 0)
        {
            parts.Add(string.Join(" · ", details));
        }

        return new SettingsRow
        {
            Header = name,
            Description = string.Join(" ", parts),
            Glyph = Glyphs.Warning,
            Content = new StatusPill { Text = "Running", Kind = StatusKind.Warning },
            StackBelowWidth = 520,
        };
    }

    private SettingsRow BuildDynamicLightingRow(DynamicLightingConflict dl)
    {
        var parts = new List<string>
        {
            "Windows Dynamic Lighting is turned on and can take over compatible lighting devices.",
        };
        if (!string.IsNullOrWhiteSpace(dl.Hint))
        {
            parts.Add(dl.Hint!);
        }
        if (dl.AffectedDevices.Count > 0)
        {
            var names = dl.AffectedDevices.Select(id => App.Store.FindDevice(id)?.Name ?? id);
            parts.Add($"Affects: {string.Join(", ", names)}.");
        }

        var right = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 12, VerticalAlignment = VerticalAlignment.Center };
        right.Children.Add(new StatusPill { Text = "Turned on", Kind = StatusKind.Warning });
        var settingsLink = new HyperlinkButton
        {
            Content = "Windows settings",
            NavigateUri = new Uri("ms-settings:personalization-lighting"),
            Padding = new Thickness(6, 4, 6, 4),
            VerticalAlignment = VerticalAlignment.Center,
        };
        AutomationProperties.SetName(settingsLink, "Open Windows Dynamic Lighting settings");
        right.Children.Add(settingsLink);

        return new SettingsRow
        {
            Header = "Windows Dynamic Lighting",
            Description = string.Join(" ", parts),
            Glyph = Glyphs.Warning,
            Content = right,
            StackBelowWidth = 600,
        };
    }

    private static SettingsRow BuildBaseConflictRow(ConflictEntry entry)
    {
        var name = string.IsNullOrWhiteSpace(entry.Name) ? "Conflicting software" : entry.Name;
        var detail = string.IsNullOrWhiteSpace(entry.Detail)
            ? $"Close {name} so Orlum can control those devices."
            : $"{entry.Detail}. Close {name} so Orlum can control those devices.";
        return new SettingsRow
        {
            Header = name,
            Description = detail,
            Glyph = Glyphs.Warning,
            Content = new StatusPill { Text = "Conflict", Kind = StatusKind.Warning },
            StackBelowWidth = 520,
        };
    }

    // ------------------------------------------------------------------ "My device isn't listed"

    private void BuildNotListedSteps()
    {
        NotListedSteps.Children.Clear();
        NotListedSteps.Children.Add(BuildStep(1,
            "Check the cable or wireless receiver",
            "Unplug it, wait a few seconds and plug it back in. Try another USB port if you can."));
        NotListedSteps.Children.Add(BuildStep(2,
            "Close other lighting apps",
            "Apps from the device's maker can hold on to the device so Orlum can't reach it."));
        NotListedSteps.Children.Add(BuildStep(3,
            "Look again",
            "Select \"Look again\" at the top of this page."));

        var cliInstalled = SupportCliLocator.IsCliInstalled();
        if (cliInstalled)
        {
            NotListedSteps.Children.Add(BuildStep(4,
                "Collect details to request support",
                "Run these commands in a terminal to gather safe, redacted details about your device. "
                + "Personal information and serial numbers are removed automatically, and nothing is sent without your review."));

            var cmdPanel = new StackPanel { Spacing = 10, Margin = new Thickness(40, 0, 0, 0) };
            foreach (var (label, command) in SupportCommands)
            {
                cmdPanel.Children.Add(BuildCopyableCommand(label, command));
            }
            var guideLink = new HyperlinkButton
            {
                Content = "Read the full device-support guide",
                NavigateUri = new Uri(SupportCliLocator.DeviceSupportGuideUrl),
                Padding = new Thickness(0, 4, 0, 4),
            };
            AutomationProperties.SetName(guideLink, "Read the full device-support guide on GitHub");
            cmdPanel.Children.Add(guideLink);
            NotListedSteps.Children.Add(cmdPanel);
        }
        else
        {
            NotListedSteps.Children.Add(BuildStep(4,
                "Ask for support for your device",
                "Follow the device-support guide to learn how to share safe, redacted device details so support can be added."));

            var linkPanel = new StackPanel { Margin = new Thickness(40, 0, 0, 0) };
            var guideLink = new HyperlinkButton
            {
                Content = "Open the device-support guide",
                NavigateUri = new Uri(SupportCliLocator.DeviceSupportGuideUrl),
                Padding = new Thickness(0, 4, 0, 4),
            };
            AutomationProperties.SetName(guideLink, "Open the device-support guide on GitHub");
            linkPanel.Children.Add(guideLink);
            NotListedSteps.Children.Add(linkPanel);
        }
    }

    private FrameworkElement BuildStep(int number, string title, string description)
    {
        var res = Application.Current.Resources;
        var numText = new TextBlock
        {
            Text = number.ToString(CultureInfo.CurrentCulture),
            FontSize = 12,
            FontWeight = Microsoft.UI.Text.FontWeights.SemiBold,
            Foreground = ThemeBrushes.Resolve(this, Res.Brush.AccentText),
            HorizontalAlignment = HorizontalAlignment.Center,
            VerticalAlignment = VerticalAlignment.Center,
        };
        AutomationProperties.SetAccessibilityView(numText, AccessibilityView.Raw);

        var badge = new Border
        {
            Width = 24,
            Height = 24,
            CornerRadius = new CornerRadius(12),
            Background = ThemeBrushes.Resolve(this, Res.Brush.AccentSoft),
            BorderBrush = ThemeBrushes.Resolve(this, Res.Brush.CardStroke),
            BorderThickness = new Thickness(1),
            VerticalAlignment = VerticalAlignment.Top,
            Margin = new Thickness(0, 1, 0, 0),
            Child = numText,
        };

        var text = new StackPanel { Spacing = 2 };
        text.Children.Add(new TextBlock { Text = title, Style = (Style)res[Res.TextStyle.BodyStrong] });
        text.Children.Add(new TextBlock { Text = description, Style = (Style)res[Res.TextStyle.Caption] });

        var g = new Grid { ColumnSpacing = 16 };
        g.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        g.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        g.Children.Add(badge);
        Grid.SetColumn(text, 1);
        g.Children.Add(text);
        return g;
    }

    private FrameworkElement BuildCopyableCommand(string label, string command)
    {
        var res = Application.Current.Resources;
        var box = new TextBox
        {
            Text = command,
            IsReadOnly = true,
            FontFamily = new FontFamily("Cascadia Mono, Consolas"),
            TextWrapping = TextWrapping.Wrap,
        };
        AutomationProperties.SetName(box, label);

        var copy = new Button { Content = "Copy", VerticalAlignment = VerticalAlignment.Top };
        AutomationProperties.SetName(copy, $"Copy command: {label}");
        copy.Click += (_, _) =>
        {
            var package = new DataPackage();
            package.SetText(command);
            Clipboard.SetContent(package);
            copy.Content = "Copied";
            App.Shell.Announce($"Copied command for {label}");
        };

        var line = new Grid { ColumnSpacing = 8 };
        line.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        line.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        line.Children.Add(box);
        Grid.SetColumn(copy, 1);
        line.Children.Add(copy);

        var block = new StackPanel { Spacing = 4 };
        block.Children.Add(new TextBlock { Text = label, Style = (Style)res[Res.TextStyle.Caption] });
        block.Children.Add(line);
        return block;
    }

    // ------------------------------------------------------------------ Troubleshooting

    private void BuildTroubleshootingCards()
    {
        TroubleshootingGrid.Children.Clear();
        _troubleshootingCols = -1;
        var res = Application.Current.Resources;

        foreach (var (glyph, title, body) in TroubleshootingItems)
        {
            var icon = new FontIcon
            {
                Glyph = glyph,
                FontSize = 16,
                Foreground = ThemeBrushes.Resolve(this, Res.Brush.TextSecondary),
                HorizontalAlignment = HorizontalAlignment.Center,
                VerticalAlignment = VerticalAlignment.Center,
            };
            AutomationProperties.SetAccessibilityView(icon, AccessibilityView.Raw);

            var plate = new Border
            {
                Width = 36,
                Height = 36,
                CornerRadius = new CornerRadius(8),
                Background = ThemeBrushes.Resolve(this, Res.Brush.Inset),
                VerticalAlignment = VerticalAlignment.Top,
                Margin = new Thickness(0, 2, 0, 0),
                Child = icon,
            };

            var text = new StackPanel { Spacing = 4 };
            text.Children.Add(new TextBlock { Text = title, Style = (Style)res[Res.TextStyle.BodyStrong] });
            text.Children.Add(new TextBlock { Text = body, Style = (Style)res[Res.TextStyle.Caption] });

            var g = new Grid { ColumnSpacing = 14 };
            g.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            g.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            g.Children.Add(plate);
            Grid.SetColumn(text, 1);
            g.Children.Add(text);

            var card = new Card { Content = g, Padding = new Thickness(16) };
            AutomationProperties.SetName(card, title);
            TroubleshootingGrid.Children.Add(card);
        }

        LayoutTroubleshooting(TroubleshootingGrid.ActualWidth > 0 ? TroubleshootingGrid.ActualWidth : TwoColumnBreakWidth);
    }

    private void LayoutTroubleshooting(double width)
    {
        var cols = width < TwoColumnBreakWidth ? 1 : 2;
        if (cols == _troubleshootingCols)
        {
            return;
        }
        _troubleshootingCols = cols;
        TroubleshootingGrid.ColumnDefinitions.Clear();
        TroubleshootingGrid.RowDefinitions.Clear();
        for (var c = 0; c < cols; c++)
        {
            TroubleshootingGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        }
        var rows = (int)Math.Ceiling(TroubleshootingGrid.Children.Count / (double)cols);
        for (var r = 0; r < rows; r++)
        {
            TroubleshootingGrid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        }
        for (var i = 0; i < TroubleshootingGrid.Children.Count; i++)
        {
            var child = (FrameworkElement)TroubleshootingGrid.Children[i];
            Grid.SetRow(child, i / cols);
            Grid.SetColumn(child, i % cols);
        }
    }
}
