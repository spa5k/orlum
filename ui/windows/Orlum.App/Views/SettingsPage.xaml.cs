// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Collections.Specialized;
using System.ComponentModel;
using System.Globalization;
using System.Reflection;
using Orlum.App.Controls;
using Orlum.App.Services;
using Orlum.Client;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Navigation;

namespace Orlum.App.Views;

/// <summary>
/// Settings page (task 4.10, design D4, D10): theme (live via <see cref="App.Settings"/>), Start with Windows
/// (via <see cref="AutostartService"/>, touching only Orlum's own HKCU Run value), Keep running in the tray,
/// conditional notification toggles (low battery only when a device reports <c>battery.level</c>; device
/// disconnected always), Service &amp; diagnostics (ported from the old Status page: daemon status, warnings,
/// clients and last changes with attribution), and About with versions, licence and catalog artwork credits.
/// </summary>
public sealed partial class SettingsPage : ShellPage
{
    private const double DetailsTwoColumnBreakWidth = 540.0;

    private readonly DispatcherQueueTimer _refreshTimer;
    private readonly string _appVersion;
    private StatusResult? _lastStatus;
    private bool _syncingControls;
    private bool _isRefreshing;
    private int _detailsCols = -1;

    public SettingsPage()
    {
        InitializeComponent();
        _appVersion = ReadAppVersion();
        SourceCodeLink.NavigateUri = new Uri(SupportCliLocator.RepositoryUrl);

        _refreshTimer = DispatcherQueue.CreateTimer();
        _refreshTimer.Interval = TimeSpan.FromSeconds(5);
        _refreshTimer.IsRepeating = true;
        _refreshTimer.Tick += (_, _) => RefreshDiagnosticsAsync().SafeFireAndForget("RefreshDiagnostics");

        ServiceDetailsGrid.SizeChanged += (_, e) => LayoutServiceDetails(e.NewSize.Width);
        UpdateAboutVersion();
    }

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        PageLayout.RegisterSection("general", "General", GeneralSection);
        PageLayout.RegisterSection("appearance", "Appearance", AppearanceSection);
        PageLayout.RegisterSection("notifications", "Notifications", NotificationsSection);
        PageLayout.RegisterSection("diagnostics", "Service & diagnostics", DiagnosticsSection);
        PageLayout.RegisterSection("about", "About", AboutSection);

        App.Settings.Changed += OnSettingsChanged;
        App.Connection.Connected += OnConnectionRestored;
        App.Connection.PropertyChanged += OnConnectionPropertyChanged;
        App.Store.Devices.CollectionChanged += OnDevicesChanged;
        App.Store.Refreshed += OnStoreRefreshed;
        App.Properties.DescriptorsChanged += OnDescriptorsChanged;
        App.Capabilities.Changed += OnCapabilitiesChanged;

        SyncAllSettingsControls();
        SyncAutostartControl();
        UpdateNotificationVisibility();
        UpdateConnectionUi();
        RenderStatus(_lastStatus);
        if (IsActive)
        {
            RefreshDiagnosticsAsync().SafeFireAndForget("RefreshDiagnostics");
        }
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        base.OnNavigatedFrom(e);
        _refreshTimer.Stop();
        App.Settings.Changed -= OnSettingsChanged;
        App.Connection.Connected -= OnConnectionRestored;
        App.Connection.PropertyChanged -= OnConnectionPropertyChanged;
        App.Store.Devices.CollectionChanged -= OnDevicesChanged;
        App.Store.Refreshed -= OnStoreRefreshed;
        App.Properties.DescriptorsChanged -= OnDescriptorsChanged;
        App.Capabilities.Changed -= OnCapabilitiesChanged;
    }

    protected override void OnActiveChanged(bool active)
    {
        base.OnActiveChanged(active);
        if (active)
        {
            SyncAutostartControl();
            RefreshDiagnosticsAsync().SafeFireAndForget("RefreshDiagnostics");
            _refreshTimer.Start();
        }
        else
        {
            _refreshTimer.Stop();
        }
    }

    // ------------------------------------------------------------------ settings controls

    private void OnSettingsChanged(object? sender, UiSettings settings) =>
        DispatcherQueue.TryEnqueue(() => SyncAllSettingsControls(settings));

    private void SyncAllSettingsControls(UiSettings? settings = null)
    {
        var s = settings ?? App.Settings.Current;
        _syncingControls = true;
        try
        {
            KeepInTraySwitch.IsOn = s.KeepInTray;
            ThemeSegmented.SelectedIndex = s.Theme switch
            {
                AppThemePreference.Light => 1,
                AppThemePreference.Dark => 2,
                _ => 0,
            };
            LowBatterySwitch.IsOn = s.Notifications.LowBattery;
            DeviceDisconnectedSwitch.IsOn = s.Notifications.DeviceDisconnected;
        }
        finally
        {
            _syncingControls = false;
        }
    }

    private void SyncAutostartControl()
    {
        _syncingControls = true;
        try
        {
            StartWithWindowsSwitch.IsOn = AutostartService.IsEnabled();
        }
        finally
        {
            _syncingControls = false;
        }
    }

    private void OnStartWithWindowsToggled(object sender, RoutedEventArgs e)
    {
        if (_syncingControls)
        {
            return;
        }
        var enabled = StartWithWindowsSwitch.IsOn;
        try
        {
            AutostartService.SetEnabled(enabled);
            App.Shell.Announce(enabled ? "Start with Windows turned on" : "Start with Windows turned off");
        }
        catch (Exception ex)
        {
            App.Shell.ShowMessage(InfoBarSeverity.Error, "Couldn't update startup setting", ex.Message, key: "autostart");
            SyncAutostartControl();
        }
    }

    private void OnKeepInTrayToggled(object sender, RoutedEventArgs e)
    {
        if (_syncingControls)
        {
            return;
        }
        TrySaveSetting(() => App.Settings.SetKeepInTray(KeepInTraySwitch.IsOn));
    }

    private void OnThemeSelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (_syncingControls || ThemeSegmented.SelectedIndex < 0)
        {
            return;
        }
        var pref = ThemeSegmented.SelectedIndex switch
        {
            1 => AppThemePreference.Light,
            2 => AppThemePreference.Dark,
            _ => AppThemePreference.System,
        };
        if (pref == App.Settings.Current.Theme)
        {
            return;
        }
        TrySaveSetting(() => App.Settings.SetTheme(pref));
    }

    private void OnLowBatteryToggled(object sender, RoutedEventArgs e)
    {
        if (_syncingControls)
        {
            return;
        }
        TrySaveSetting(() => App.Settings.SetLowBatteryNotifications(LowBatterySwitch.IsOn));
    }

    private void OnDeviceDisconnectedToggled(object sender, RoutedEventArgs e)
    {
        if (_syncingControls)
        {
            return;
        }
        TrySaveSetting(() => App.Settings.SetDeviceDisconnectedNotifications(DeviceDisconnectedSwitch.IsOn));
    }

    private void TrySaveSetting(Action save)
    {
        try
        {
            save();
        }
        catch (Exception ex)
        {
            App.Shell.ShowMessage(InfoBarSeverity.Error, "Couldn't save your settings", ex.Message, key: "settings-save");
            SyncAllSettingsControls();
        }
    }

    // ------------------------------------------------------------------ conditional notifications

    private void OnDevicesChanged(object? sender, NotifyCollectionChangedEventArgs e) => UpdateNotificationVisibility();

    private void OnStoreRefreshed(object? sender, EventArgs e)
    {
        UpdateNotificationVisibility();
        if (_lastStatus is not null)
        {
            RenderChanges(_lastStatus.LastChanges);
        }
    }

    private void OnDescriptorsChanged(object? sender, string deviceId) => UpdateNotificationVisibility();

    private void OnCapabilitiesChanged(object? sender, EventArgs e) => UpdateNotificationVisibility();

    private void UpdateNotificationVisibility()
    {
        var hasBattery = App.Capabilities.HasProperties
            && App.Store.Devices.Any(d =>
                d.Summary.Properties.Any(p => string.Equals(p.Id, PropertyIds.BatteryLevel, StringComparison.Ordinal))
                || App.Properties.GetEntry(d.Id, PropertyIds.BatteryLevel) is not null);
        LowBatteryRow.Visibility = hasBattery ? Visibility.Visible : Visibility.Collapsed;
    }

    // ------------------------------------------------------------------ Service & diagnostics

    private void OnConnectionRestored(object? sender, EventArgs e)
    {
        UpdateConnectionUi();
        UpdateAboutVersion();
        RefreshDiagnosticsAsync().SafeFireAndForget("RefreshDiagnostics");
    }

    private void OnConnectionPropertyChanged(object? sender, PropertyChangedEventArgs e)
    {
        UpdateConnectionUi();
        UpdateAboutVersion();
    }

    private void OnRefreshDiagnosticsClicked(object sender, RoutedEventArgs e) =>
        RefreshDiagnosticsAsync(announce: true).SafeFireAndForget("RefreshDiagnostics");

    private void UpdateConnectionUi()
    {
        var c = App.Connection;
        if (c.IsConnected)
        {
            ConnectionPill.Text = "Connected";
            ConnectionPill.Kind = StatusKind.Good;
        }
        else if (c.IsConnecting)
        {
            ConnectionPill.Text = "Connecting…";
            ConnectionPill.Kind = StatusKind.Warning;
        }
        else
        {
            ConnectionPill.Text = "Disconnected";
            ConnectionPill.Kind = StatusKind.Bad;
        }
        RefreshDiagnosticsButton.IsEnabled = !_isRefreshing && c.IsConnected;
    }

    private async Task RefreshDiagnosticsAsync(bool announce = false)
    {
        if (_isRefreshing)
        {
            return;
        }
        if (App.Connection.Client is not { IsConnected: true } client)
        {
            UpdateConnectionUi();
            return;
        }

        _isRefreshing = true;
        RefreshDiagnosticsButton.IsEnabled = false;
        RefreshSpinner.IsActive = PreviewTimer.AnimationsEnabled;
        RefreshSpinner.Visibility = Visibility.Visible;
        RefreshIcon.Visibility = Visibility.Collapsed;

        try
        {
            var status = await client.GetStatusAsync(NavigationToken);
            _lastStatus = status;
            RenderStatus(status);
            LastUpdatedText.Text = $"Updated {DateTime.Now.ToString("T", CultureInfo.CurrentCulture)}";
            UpdateAboutVersion();
            if (announce)
            {
                App.Shell.Announce("Service status refreshed");
            }
        }
        catch (OrlumException ex)
        {
            App.Shell.ShowError("Couldn't load service status", ex);
        }
        finally
        {
            _isRefreshing = false;
            RefreshSpinner.IsActive = false;
            RefreshSpinner.Visibility = Visibility.Collapsed;
            RefreshIcon.Visibility = Visibility.Visible;
            UpdateConnectionUi();
        }
    }

    private void RenderStatus(StatusResult? status)
    {
        // Warnings
        WarningsPanel.Children.Clear();
        if (status is { Warnings.Count: > 0 })
        {
            foreach (var w in status.Warnings)
            {
                var msg = string.IsNullOrWhiteSpace(w.Hint) ? w.Message : $"{w.Message}\n{w.Hint}";
                WarningsPanel.Children.Add(new InfoBar
                {
                    Severity = InfoBarSeverity.Warning,
                    IsOpen = true,
                    IsClosable = false,
                    Title = string.IsNullOrWhiteSpace(w.Code) ? "Warning" : w.Code,
                    Message = msg,
                });
            }
            WarningsPanel.Visibility = Visibility.Visible;
        }
        else
        {
            WarningsPanel.Visibility = Visibility.Collapsed;
        }

        // Service detail pairs
        var items = new List<(string Label, string Value, bool Monospace)>
        {
            ("Service version", status is null || string.IsNullOrWhiteSpace(status.DaemonVersion) ? "—" : $"v{status.DaemonVersion}", false),
            ("Protocol", status is null ? "—" : $"v{status.Protocol}", false),
            ("Mode", status is null ? "—" : FormatMode(status.Mode), false),
            ("Process ID", status is null ? "—" : status.Pid.ToString(CultureInfo.InvariantCulture), true),
            ("Uptime", status is null ? "—" : FormatUptime(status.UptimeS), false),
            ("Started at", status is null ? "—" : FormatTimestamp(status.StartedAt), false),
            ("Scan state", status is null || string.IsNullOrWhiteSpace(status.Scan) ? "—" : status.Scan, false),
            ("Devices", status is null ? "—" : FormatDeviceCounts(status.Devices), false),
        };
        if (status is { Instance.Length: > 0 })
        {
            items.Add(("Instance", status.Instance, true));
        }

        var res = Application.Current.Resources;
        ServiceDetailsGrid.Children.Clear();
        _detailsCols = -1;
        foreach (var (label, value, mono) in items)
        {
            var block = new StackPanel { Spacing = 2 };
            block.Children.Add(new TextBlock { Text = label, Style = (Style)res[Res.TextStyle.Caption] });
            var valText = new TextBlock
            {
                Text = value,
                Style = (Style)res[Res.TextStyle.Body],
                IsTextSelectionEnabled = true,
            };
            if (mono)
            {
                valText.FontFamily = new FontFamily("Cascadia Mono, Consolas");
            }
            block.Children.Add(valText);
            ServiceDetailsGrid.Children.Add(block);
        }
        LayoutServiceDetails(ServiceDetailsGrid.ActualWidth > 0 ? ServiceDetailsGrid.ActualWidth : DetailsTwoColumnBreakWidth);

        DataDirText.Text = status is null || string.IsNullOrWhiteSpace(status.DataDir) ? "—" : status.DataDir;
        LogDirText.Text = status is null || string.IsNullOrWhiteSpace(status.LogDir) ? "—" : status.LogDir;

        RenderClients(status?.Clients ?? []);
        RenderChanges(status?.LastChanges ?? []);
    }

    private void LayoutServiceDetails(double width)
    {
        var cols = width < DetailsTwoColumnBreakWidth ? 1 : 2;
        if (cols == _detailsCols)
        {
            return;
        }
        _detailsCols = cols;
        ServiceDetailsGrid.ColumnDefinitions.Clear();
        ServiceDetailsGrid.RowDefinitions.Clear();
        for (var c = 0; c < cols; c++)
        {
            ServiceDetailsGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        }
        var rows = (int)Math.Ceiling(ServiceDetailsGrid.Children.Count / (double)cols);
        for (var r = 0; r < rows; r++)
        {
            ServiceDetailsGrid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        }
        for (var i = 0; i < ServiceDetailsGrid.Children.Count; i++)
        {
            var child = (FrameworkElement)ServiceDetailsGrid.Children[i];
            Grid.SetRow(child, i / cols);
            Grid.SetColumn(child, i % cols);
        }
    }

    private void RenderClients(IReadOnlyList<ConnectedClient> clients)
    {
        var res = Application.Current.Resources;
        ClientsList.Children.Clear();
        ClientsCountText.Text = clients.Count switch
        {
            0 => "None",
            1 => "1 connected",
            var n => $"{n} connected",
        };
        if (clients.Count == 0)
        {
            ClientsList.Children.Add(new TextBlock
            {
                Text = "No connected clients reported.",
                Style = (Style)res[Res.TextStyle.Caption],
            });
            return;
        }

        foreach (var c in clients)
        {
            var name = string.IsNullOrWhiteSpace(c.Name) ? "Unnamed client" : c.Name;
            var kind = string.IsNullOrWhiteSpace(c.Kind) ? "other" : c.Kind;
            var since = FormatTimestamp(c.ConnectedAt);

            var row = new Grid { ColumnSpacing = 12, RowSpacing = 4 };
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            row.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            row.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });

            var nameBlock = new TextBlock { Text = name, Style = (Style)res[Res.TextStyle.Body], VerticalAlignment = VerticalAlignment.Center };
            var right = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 10, VerticalAlignment = VerticalAlignment.Center };
            right.Children.Add(new StatusPill { Text = kind, Kind = StatusKind.Neutral, ShowDot = false });
            right.Children.Add(new TextBlock { Text = since, Style = (Style)res[Res.TextStyle.Caption], VerticalAlignment = VerticalAlignment.Center });

            row.Children.Add(nameBlock);
            Grid.SetColumn(right, 1);
            row.Children.Add(right);
            row.SizeChanged += (_, e) =>
            {
                var narrow = e.NewSize.Width < 420;
                Grid.SetRow(right, narrow ? 1 : 0);
                Grid.SetColumn(right, narrow ? 0 : 1);
                right.HorizontalAlignment = narrow ? HorizontalAlignment.Left : HorizontalAlignment.Right;
            };
            ClientsList.Children.Add(row);
        }
    }

    private void RenderChanges(IReadOnlyList<LastChange> changes)
    {
        var res = Application.Current.Resources;
        ChangesList.Children.Clear();
        if (changes.Count == 0)
        {
            ChangesList.Children.Add(new TextBlock
            {
                Text = "No recent lighting changes recorded yet.",
                Style = (Style)res[Res.TextStyle.Caption],
            });
            return;
        }

        var ordered = changes
            .Select((c, idx) => (Change: c, Index: idx, Parsed: TryParseTimestamp(c.At)))
            .OrderByDescending(x => x.Parsed ?? DateTimeOffset.MinValue)
            .ThenByDescending(x => x.Change.At, StringComparer.Ordinal)
            .ThenByDescending(x => x.Index);

        foreach (var entry in ordered)
        {
            var c = entry.Change;
            var deviceName = App.Store.FindDevice(c.DeviceId)?.Name;
            var hasName = !string.IsNullOrWhiteSpace(deviceName);
            var clientLabel = string.IsNullOrWhiteSpace(c.Client) ? "unknown" : c.Client;
            var methodLabel = string.IsNullOrWhiteSpace(c.Method) ? "—" : c.Method;
            var timeLabel = FormatTimestamp(c.At);

            var left = new StackPanel { Spacing = 2, VerticalAlignment = VerticalAlignment.Center };
            left.Children.Add(new TextBlock
            {
                Text = hasName ? deviceName! : c.DeviceId,
                Style = (Style)res[Res.TextStyle.BodyStrong],
            });
            if (hasName)
            {
                left.Children.Add(new TextBlock
                {
                    Text = c.DeviceId,
                    Style = (Style)res[Res.TextStyle.Caption],
                    FontFamily = new FontFamily("Cascadia Mono, Consolas"),
                    IsTextSelectionEnabled = true,
                });
            }

            var attribution = new StackPanel { Spacing = 2, VerticalAlignment = VerticalAlignment.Center };
            var clientText = new TextBlock
            {
                Text = clientLabel,
                FontFamily = new FontFamily("Cascadia Mono, Consolas"),
                FontSize = 12,
                TextWrapping = TextWrapping.Wrap,
                IsTextSelectionEnabled = true,
                HorizontalAlignment = HorizontalAlignment.Right,
            };
            var methodText = new TextBlock
            {
                Text = $"{methodLabel} · {timeLabel}",
                Style = (Style)res[Res.TextStyle.Caption],
                HorizontalAlignment = HorizontalAlignment.Right,
            };
            attribution.Children.Add(clientText);
            attribution.Children.Add(methodText);

            var row = new Grid { ColumnSpacing = 16, RowSpacing = 4 };
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            row.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            row.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });

            row.Children.Add(left);
            Grid.SetColumn(attribution, 1);
            row.Children.Add(attribution);
            row.SizeChanged += (_, e) =>
            {
                var narrow = e.NewSize.Width < 500;
                Grid.SetRow(attribution, narrow ? 1 : 0);
                Grid.SetColumn(attribution, narrow ? 0 : 1);
                var align = narrow ? HorizontalAlignment.Left : HorizontalAlignment.Right;
                attribution.HorizontalAlignment = align;
                clientText.HorizontalAlignment = align;
                methodText.HorizontalAlignment = align;
            };
            ChangesList.Children.Add(row);
        }
    }

    // ------------------------------------------------------------------ About & artwork credits

    private void UpdateAboutVersion()
    {
        var daemonVer = _lastStatus?.DaemonVersion;
        if (string.IsNullOrWhiteSpace(daemonVer))
        {
            daemonVer = App.Connection.Hello?.DaemonVersion;
        }
        AboutVersionText.Text = string.IsNullOrWhiteSpace(daemonVer)
            ? $"App version v{_appVersion}"
            : $"App version v{_appVersion} · Service v{daemonVer}";
    }

    private async void OnViewArtworkCreditsClicked(object sender, RoutedEventArgs e)
    {
        try
        {
            await ShowArtworkCreditsAsync();
        }
        catch (Exception ex)
        {
            AppLog.Error("Showing the artwork credits", ex);
        }
    }

    private async Task ShowArtworkCreditsAsync()
    {
        var res = Application.Current.Resources;
        var content = new StackPanel { Spacing = 14, MaxWidth = 580 };
        var files = FindAttributionFiles();

        if (files.Count == 0)
        {
            content.Children.Add(new TextBlock
            {
                Text = "No local catalog attribution file was found beside the app. You can read the artwork credits online.",
                Style = (Style)res[Res.TextStyle.Body],
            });
        }
        else
        {
            foreach (var (heading, path) in files)
            {
                if (!string.IsNullOrWhiteSpace(heading))
                {
                    content.Children.Add(new TextBlock
                    {
                        Text = heading,
                        Style = (Style)res[Res.TextStyle.SectionTitle],
                    });
                }
                RenderAttributionFile(content, path, res);
            }
        }

        var link = new HyperlinkButton
        {
            Content = "View ATTRIBUTION.md on GitHub",
            NavigateUri = new Uri(SupportCliLocator.AttributionUrl),
            Padding = new Thickness(0, 4, 0, 4),
        };
        AutomationProperties.SetName(link, "View catalog artwork credits on GitHub");
        content.Children.Add(link);

        var dialog = new ContentDialog
        {
            XamlRoot = XamlRoot,
            Title = "Artwork credits",
            Content = new ScrollViewer
            {
                Content = content,
                VerticalScrollBarVisibility = ScrollBarVisibility.Auto,
                MaxHeight = 460,
            },
            CloseButtonText = "Close",
            DefaultButton = ContentDialogButton.Close,
            RequestedTheme = ActualTheme,
        };
        await dialog.ShowAsync();
    }

    private static List<(string Heading, string FilePath)> FindAttributionFiles()
    {
        var found = new List<(string, string)>();
        var seen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);

        foreach (var root in App.Catalog.Roots)
        {
            var path = Path.Combine(root.Dir, "ATTRIBUTION.md");
            if (File.Exists(path) && seen.Add(Path.GetFullPath(path)))
            {
                var heading = root.IsPack && root.Pack is { } pack
                    ? $"Asset pack: {pack.Name} ({pack.Version}, {pack.License})"
                    : "Built-in device catalog";
                found.Add((heading, path));
            }
        }

        if (App.Catalog.Locations.BuiltIn is { } builtIn)
        {
            var path = Path.Combine(builtIn, "ATTRIBUTION.md");
            if (File.Exists(path) && seen.Add(Path.GetFullPath(path)))
            {
                found.Add(("Built-in device catalog", path));
            }
        }

        return found;
    }

    private static void RenderAttributionFile(StackPanel target, string path, ResourceDictionary res)
    {
        string[] lines;
        try
        {
            lines = File.ReadAllLines(path);
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
        {
            target.Children.Add(new TextBlock
            {
                Text = $"Couldn't read {Path.GetFileName(path)}: {ex.Message}",
                Style = (Style)res[Res.TextStyle.Caption],
            });
            return;
        }

        var rows = new List<string[]>();
        string[]? headers = null;
        foreach (var raw in lines)
        {
            var line = raw.Trim();
            if (line.Length == 0 || line.StartsWith("<!--", StringComparison.Ordinal) || line.StartsWith("# ", StringComparison.Ordinal))
            {
                continue;
            }
            if (line.StartsWith('|') && line.EndsWith('|'))
            {
                var cells = line.Trim('|').Split('|').Select(c => c.Trim().Trim('`')).ToArray();
                if (cells.All(c => c.Length > 0 && c.All(ch => ch is '-' or ':')))
                {
                    continue; // Markdown table separator row
                }
                if (headers is null)
                {
                    headers = cells;
                }
                else
                {
                    rows.Add(cells);
                }
                continue;
            }
            target.Children.Add(new TextBlock
            {
                Text = line.Replace("`", "", StringComparison.Ordinal),
                Style = (Style)res[Res.TextStyle.Body],
            });
        }

        if (rows.Count == 0)
        {
            return;
        }

        int Col(string name) =>
            headers is null ? -1 : Array.FindIndex(headers, h => string.Equals(h, name, StringComparison.OrdinalIgnoreCase));

        var nameIdx = Col("Name");
        var entryIdx = Col("Entry");
        var artIdx = Col("Art");
        var licenceIdx = Col("Licence") is >= 0 and var li ? li : Col("License");
        var authorIdx = Col("Author");
        var sourceIdx = Col("Source");

        var list = new StackPanel { Spacing = 8 };
        foreach (var r in rows)
        {
            string Cell(int idx) => idx >= 0 && idx < r.Length ? r[idx] : "";
            var title = Cell(nameIdx);
            if (string.IsNullOrWhiteSpace(title))
            {
                title = Cell(entryIdx);
            }
            var meta = new[] { Cell(licenceIdx), Cell(authorIdx), Cell(artIdx), Cell(sourceIdx) }
                .Where(s => !string.IsNullOrWhiteSpace(s));
            var item = new StackPanel { Spacing = 1 };
            item.Children.Add(new TextBlock { Text = title, Style = (Style)res[Res.TextStyle.BodyStrong] });
            item.Children.Add(new TextBlock { Text = string.Join(" · ", meta), Style = (Style)res[Res.TextStyle.Caption] });
            list.Children.Add(item);
        }
        target.Children.Add(list);
    }

    // ------------------------------------------------------------------ formatting helpers

    private static string ReadAppVersion()
    {
        var asm = typeof(App).Assembly;
        var infoVer = asm.GetCustomAttribute<AssemblyInformationalVersionAttribute>()?.InformationalVersion;
        if (infoVer is not null && infoVer.IndexOf('+', StringComparison.Ordinal) is >= 0 and var plus)
        {
            infoVer = infoVer[..plus];
        }
        return !string.IsNullOrWhiteSpace(infoVer)
            ? infoVer
            : asm.GetName().Version?.ToString(3) ?? "0.0.0";
    }

    private static string FormatMode(string? mode) => mode switch
    {
        "service" => "Windows service",
        "run" => "Foreground daemon",
        null or "" => "—",
        var other => other,
    };

    private static string FormatUptime(ulong seconds)
    {
        var ts = TimeSpan.FromSeconds(seconds);
        if (ts.Days > 0)
        {
            return $"{ts.Days}d {ts.Hours}h {ts.Minutes}m";
        }
        if (ts.Hours > 0)
        {
            return $"{ts.Hours}h {ts.Minutes}m {ts.Seconds}s";
        }
        if (ts.Minutes > 0)
        {
            return $"{ts.Minutes}m {ts.Seconds}s";
        }
        return $"{ts.Seconds}s";
    }

    private static string FormatDeviceCounts(DeviceCounts counts)
    {
        if (counts.Total == 0)
        {
            return "0 devices";
        }
        if (counts.ByStatus.Count == 0)
        {
            return counts.Total == 1 ? "1 device" : $"{counts.Total} devices";
        }
        var breakdown = string.Join(", ", counts.ByStatus
            .OrderBy(kv => kv.Key, StringComparer.Ordinal)
            .Select(kv => $"{kv.Value} {kv.Key.Replace('_', ' ')}"));
        return $"{counts.Total} total ({breakdown})";
    }

    private static DateTimeOffset? TryParseTimestamp(string? raw) =>
        !string.IsNullOrWhiteSpace(raw)
            && DateTimeOffset.TryParse(raw, CultureInfo.InvariantCulture, DateTimeStyles.RoundtripKind, out var dto)
            ? dto
            : null;

    private static string FormatTimestamp(string? raw)
    {
        if (string.IsNullOrWhiteSpace(raw))
        {
            return "—";
        }
        return TryParseTimestamp(raw) is { } dto
            ? dto.ToLocalTime().ToString("g", CultureInfo.CurrentCulture)
            : raw;
    }
}
