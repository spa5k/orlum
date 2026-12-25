// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Collections.Specialized;
using System.ComponentModel;
using System.Globalization;
using Orlum.App.Controls;
using Orlum.App.Services;
using Orlum.Client;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Navigation;

namespace Orlum.App.Views;

/// <summary>
/// Settings, like Windows 11 Settings: App theme (live via <see cref="App.Settings"/>), Start with Windows (via
/// <see cref="AutostartService"/>, only Orlum's own HKCU Run value), Keep running in the tray, notifications (low
/// battery only when a device reports <c>battery.level</c>), About (version, licence, source code, picture credits)
/// and, last and closed, Service &amp; diagnostics with everything technical. The diagnostics refresh every few seconds
/// while that card is open; the card itself only says whether the service runs and its version.
/// </summary>
public sealed partial class SettingsPage : ShellPage
{
    private const int ThemeLight = 0;
    private const int ThemeDark = 1;
    private const int ThemeSystem = 2;
    private const int MaxChanges = 5;
    private const string LicenceUrl = SupportCliLocator.RepositoryUrl + "/blob/main/LICENSE";

    private readonly DispatcherQueueTimer _refreshTimer;
    private StatusResult? _lastStatus;
    private string _shownDiagnostics = "";
    private bool _syncingControls;
    private bool _isRefreshing;

    public SettingsPage()
    {
        InitializeComponent();

        _refreshTimer = DispatcherQueue.CreateTimer();
        _refreshTimer.Interval = TimeSpan.FromSeconds(5);
        _refreshTimer.IsRepeating = true;
        _refreshTimer.Tick += (_, _) => RefreshDiagnosticsAsync().SafeFireAndForget("RefreshDiagnostics");

        BuildAbout();
    }

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        // The keys search uses (SearchIndex.FixedSections).
        PageLayout.RegisterSection("theme", "App theme", ThemeRow);
        PageLayout.RegisterSection("startup", "Start with Windows", StartupRow);
        PageLayout.RegisterSection("tray", "Keep running in the tray", TrayRow);
        PageLayout.RegisterSection("notifications", "Notifications", NotificationsSection);
        PageLayout.RegisterSection("updates", "Updates", UpdatesSection);
        PageLayout.RegisterSection("about", "About", AboutExpander);
        PageLayout.RegisterSection("service", "Service & diagnostics", ServiceExpander);

        App.Settings.Changed += OnSettingsChanged;
        App.Updates.Changed += OnUpdateChanged;
        RenderUpdate();
        App.Connection.PropertyChanged += OnConnectionPropertyChanged;
        App.Store.Devices.CollectionChanged += OnDevicesChanged;
        App.Store.Refreshed += OnStoreRefreshed;
        App.Properties.DescriptorsChanged += OnDescriptorsChanged;
        App.Capabilities.Changed += OnCapabilitiesChanged;

        SyncAllSettingsControls();
        SyncAutostartControl();
        UpdateNotificationVisibility();
        RenderDiagnostics();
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
        App.Updates.Changed -= OnUpdateChanged;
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
        }
        UpdateTimer();
    }

    /// <summary>Search opens the card it points at.</summary>
    public override bool NavigateToSection(string section)
    {
        if (string.Equals(section, "service", StringComparison.OrdinalIgnoreCase))
        {
            ServiceExpander.IsExpanded = true;
        }
        else if (string.Equals(section, "about", StringComparison.OrdinalIgnoreCase))
        {
            AboutExpander.IsExpanded = true;
        }
        return base.NavigateToSection(section);
    }

    // ------------------------------------------------------------------ settings

    private void OnSettingsChanged(object? sender, UiSettings settings) =>
        DispatcherQueue.TryEnqueue(() => SyncAllSettingsControls(settings));

    private void SyncAllSettingsControls(UiSettings? settings = null)
    {
        var s = settings ?? App.Settings.Current;
        _syncingControls = true;
        try
        {
            KeepInTraySwitch.IsOn = s.KeepInTray;
            ThemeCombo.SelectedIndex = s.Theme switch
            {
                AppThemePreference.Light => ThemeLight,
                AppThemePreference.Dark => ThemeDark,
                _ => ThemeSystem,
            };
            CheckForUpdatesSwitch.IsOn = s.CheckForUpdates;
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
            App.Settings.SetStartWithWindows(enabled);
            App.Shell.Announce(enabled ? "Start with Windows turned on" : "Start with Windows turned off");
        }
        catch (Exception ex)
        {
            App.Shell.ShowMessage(InfoBarSeverity.Error, "Couldn't change Start with Windows", ex.Message, key: "autostart");
            SyncAutostartControl();
        }
    }

    private void OnKeepInTrayToggled(object sender, RoutedEventArgs e)
    {
        if (!_syncingControls)
        {
            TrySaveSetting(() => App.Settings.SetKeepInTray(KeepInTraySwitch.IsOn));
        }
    }

    private void OnThemeSelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (_syncingControls || ThemeCombo.SelectedIndex < 0)
        {
            return;
        }
        var pref = ThemeCombo.SelectedIndex switch
        {
            ThemeLight => AppThemePreference.Light,
            ThemeDark => AppThemePreference.Dark,
            _ => AppThemePreference.System,
        };
        if (pref != App.Settings.Current.Theme)
        {
            TrySaveSetting(() => App.Settings.SetTheme(pref));
        }
    }

    // ------------------------------------------------------------------ updates

    private void OnUpdateChanged(object? sender, EventArgs e) => RenderUpdate();

    private void RenderUpdate()
    {
        var words = UpdateWords.For(App.Updates.State, App.Updates.Latest, App.AppVersion);
        UpdateRow.Description = words.Detail;
        UpdateButton.Content = words.Action;
        UpdateButton.IsEnabled = !App.Updates.IsBusy;
        UpdateProgress.IsActive = App.Updates.IsBusy;
        UpdateProgress.Visibility = App.Updates.IsBusy ? Visibility.Visible : Visibility.Collapsed;
        var notes = App.Updates.Latest?.Url;
        UpdateNotesLink.NavigateUri = notes;
        UpdateNotesLink.Visibility = notes is null ? Visibility.Collapsed : Visibility.Visible;
    }

    private void OnUpdateClicked(object sender, RoutedEventArgs e) =>
        (App.Updates.Latest is null ? App.Updates.CheckAsync() : App.Updates.InstallAsync()).SafeFireAndForget("Updating");

    private void OnCheckForUpdatesToggled(object sender, RoutedEventArgs e)
    {
        if (!_syncingControls)
        {
            TrySaveSetting(() => App.Settings.SetCheckForUpdates(CheckForUpdatesSwitch.IsOn));
        }
    }

    private void OnLowBatteryToggled(object sender, RoutedEventArgs e)
    {
        if (!_syncingControls)
        {
            TrySaveSetting(() => App.Settings.SetLowBatteryNotifications(LowBatterySwitch.IsOn));
        }
    }

    private void OnDeviceDisconnectedToggled(object sender, RoutedEventArgs e)
    {
        if (!_syncingControls)
        {
            TrySaveSetting(() => App.Settings.SetDeviceDisconnectedNotifications(DeviceDisconnectedSwitch.IsOn));
        }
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

    // ------------------------------------------------------------------ notifications

    private void OnDevicesChanged(object? sender, NotifyCollectionChangedEventArgs e) => UpdateNotificationVisibility();

    private void OnStoreRefreshed(object? sender, EventArgs e)
    {
        UpdateNotificationVisibility();
        RenderDiagnostics();
    }

    private void OnDescriptorsChanged(object? sender, string deviceId) => UpdateNotificationVisibility();

    private void OnCapabilitiesChanged(object? sender, EventArgs e) => UpdateNotificationVisibility();

    /// <summary>"Low battery" only when a device reports a battery.</summary>
    private void UpdateNotificationVisibility()
    {
        var hasBattery = App.Capabilities.HasProperties
            && App.Store.Devices.Any(d =>
                d.Summary.Properties.Any(p => string.Equals(p.Id, PropertyIds.BatteryLevel, StringComparison.Ordinal))
                || App.Properties.GetEntry(d.Id, PropertyIds.BatteryLevel) is not null);
        LowBatteryRow.Visibility = hasBattery ? Visibility.Visible : Visibility.Collapsed;
    }

    // ------------------------------------------------------------------ About

    private void BuildAbout()
    {
        AboutExpander.Description = $"Version {App.AppVersion}";
        var licence = Link("Read the licence", LicenceUrl, "Read Orlum's licence");
        var source = Link("github.com/spa5k/orlum", SupportCliLocator.RepositoryUrl, "Open Orlum's source code");
        AboutExpander.Items = new List<object>
        {
            new SettingsRow
            {
                Header = "Licence",
                Description = "Free software under the GNU General Public License, version 3 or later",
                Content = licence,
            },
            new SettingsRow { Header = "Source code", Description = "Read the code, report a problem or ask for a device", Content = source },
            SettingsRow.Link("Picture credits", "Who drew the device pictures", null, () => ShowPictureCreditsAsync().SafeFireAndForget("PictureCredits")),
        };
    }

    private static HyperlinkButton Link(string text, string url, string name)
    {
        // The link's text, not its padding, lines up with the values in the other rows.
        var link = new HyperlinkButton { Content = text, NavigateUri = new Uri(url), Margin = new Thickness(0, 0, -11, 0) };
        AutomationProperties.SetName(link, name);
        return link;
    }

    // ------------------------------------------------------------------ Service & diagnostics

    private void OnConnectionPropertyChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName is nameof(ConnectionService.IsConnected))
        {
            if (App.Connection.IsConnected)
            {
                RefreshDiagnosticsAsync().SafeFireAndForget("RefreshDiagnostics");
            }
            RenderDiagnostics();
        }
    }

    private void OnServiceExpanded(object? sender, EventArgs e)
    {
        RefreshDiagnosticsAsync().SafeFireAndForget("RefreshDiagnostics");
        UpdateTimer();
    }

    private void OnServiceCollapsed(object? sender, EventArgs e) => UpdateTimer();

    /// <summary>Refresh every few seconds only while the page is shown and the card is open.</summary>
    private void UpdateTimer()
    {
        if (IsActive && ServiceExpander.IsExpanded)
        {
            _refreshTimer.Start();
        }
        else
        {
            _refreshTimer.Stop();
        }
    }

    private async Task RefreshDiagnosticsAsync()
    {
        if (_isRefreshing || App.Connection.Client is not { IsConnected: true } client)
        {
            return;
        }
        _isRefreshing = true;
        try
        {
            _lastStatus = await client.GetStatusAsync(NavigationToken);
            RenderDiagnostics();
        }
        catch (OrlumException)
        {
            // The card says "Not connected" when the connection is gone; a failed refresh keeps the last answer.
        }
        catch (OperationCanceledException)
        {
            // The page was left.
        }
        finally
        {
            _isRefreshing = false;
        }
    }

    /// <summary>The card's summary and, when the content changed, its rows (so an open card does not flicker).</summary>
    private void RenderDiagnostics()
    {
        var connected = App.Connection.IsConnected;
        var status = _lastStatus;
        var version = status?.DaemonVersion is { Length: > 0 } v ? v : App.Connection.Hello?.DaemonVersion;
        ServiceExpander.Description = DiagnosticsWording.Summary(connected, version, status?.Warnings.Count ?? 0);

        var rows = new List<(string Header, string? Description, string? Value, string? Folder, bool Warning)>();
        if (status is not null)
        {
            foreach (var w in status.Warnings)
            {
                rows.Add((w.Message, string.IsNullOrWhiteSpace(w.Hint) ? null : w.Hint, null, null, true));
            }
            rows.Add(("Service version", null, $"{status.DaemonVersion} (protocol {status.Protocol.ToString(CultureInfo.InvariantCulture)})", null, false));
            rows.Add(("Runs as", null, $"{DiagnosticsWording.Mode(status.Mode)}, process {status.Pid.ToString(CultureInfo.InvariantCulture)}", null, false));
            rows.Add(("Running since", null, FormatTimestamp(status.StartedAt) ?? "Unknown", null, false));
            rows.Add(("Devices found", null, DiagnosticsWording.DeviceCounts(status.Devices), null, false));
            rows.Add(("Connection", null, PipeName.For(status.Instance is { Length: > 0 } i ? i : App.Connection.Instance), null, false));
            if (!string.IsNullOrWhiteSpace(status.DataDir))
            {
                rows.Add(("Data folder", status.DataDir, null, status.DataDir, false));
            }
            if (!string.IsNullOrWhiteSpace(status.LogDir))
            {
                rows.Add(("Logs", status.LogDir, null, status.LogDir, false));
            }
            rows.Add(("Apps using the service", ClientLines(status.Clients), status.Clients.Count.ToString(CultureInfo.CurrentCulture), null, false));
            rows.Add(("Last changes", ChangeLines(status.LastChanges), null, null, false));
        }
        else
        {
            rows.Add((connected ? "Loading…" : "Orlum isn't connected to its service", null, null, null, false));
        }

        var signature = string.Join("\u001f", rows.Select(r => $"{r.Header}|{r.Description}|{r.Value}|{r.Folder}|{r.Warning}"));
        if (signature == _shownDiagnostics)
        {
            return;
        }
        _shownDiagnostics = signature;
        ServiceExpander.Items = rows.Select(r => (object)DiagnosticsRow(r.Header, r.Description, r.Value, r.Folder, r.Warning)).ToList();
    }

    private static SettingsRow DiagnosticsRow(string header, string? description, string? value, string? folder, bool warning)
    {
        var row = new SettingsRow { Header = header, Description = description!, Glyph = warning ? Glyphs.Warning : null };
        if (folder is not null)
        {
            var open = new Button { Content = "Open" };
            AutomationProperties.SetName(open, $"Open {header.ToLowerInvariant()}");
            open.Click += (_, _) => _ = Windows.System.Launcher.LaunchFolderPathAsync(folder);
            row.Content = open;
        }
        else if (value is not null)
        {
            var text = new TextBlock
            {
                Text = value,
                IsTextSelectionEnabled = true,
                TextWrapping = TextWrapping.Wrap,
                Style = UiFactory.S(Res.TextStyle.Body),
            };
            ThemeBrushes.Bind(text, TextBlock.ForegroundProperty, Res.Brush.TextSecondary);
            row.Content = text;
        }
        return row;
    }

    private static string ClientLines(IReadOnlyList<ConnectedClient> clients) =>
        clients.Count == 0
            ? "None"
            : string.Join("\n", clients.Select(c =>
                $"{(string.IsNullOrWhiteSpace(c.Name) ? "Unnamed" : c.Name)} ({DiagnosticsWording.ClientKind(c.Kind).ToLowerInvariant()}), since {FormatTimestamp(c.ConnectedAt) ?? "unknown"}"));

    private static string ChangeLines(IReadOnlyList<LastChange> changes)
    {
        if (changes.Count == 0)
        {
            return "No changes yet";
        }
        return string.Join("\n", changes
            .Select((c, i) => (Change: c, Index: i, At: TryParseTimestamp(c.At)))
            .OrderByDescending(x => x.At ?? DateTimeOffset.MinValue)
            .ThenByDescending(x => x.Index)
            .Take(MaxChanges)
            .Select(x =>
            {
                var c = x.Change;
                var device = App.Store.FindDevice(c.DeviceId)?.Name ?? c.DeviceId;
                var by = string.IsNullOrWhiteSpace(c.Client) ? "unknown" : c.Client;
                var how = string.IsNullOrWhiteSpace(c.Method) ? "" : $" ({c.Method})";
                return $"{device}: {by}{how}, {FormatTimestamp(c.At) ?? "unknown time"}";
            }));
    }

    // ------------------------------------------------------------------ picture credits

    private async Task ShowPictureCreditsAsync()
    {
        var content = new StackPanel { Spacing = 14, MaxWidth = 580 };
        var files = FindAttributionFiles();
        if (files.Count == 0)
        {
            content.Children.Add(new TextBlock
            {
                Text = "The credits file isn't installed with this copy of Orlum. You can read the credits online.",
                Style = UiFactory.S(Res.TextStyle.Body),
                TextWrapping = TextWrapping.Wrap,
            });
        }
        foreach (var (heading, path) in files)
        {
            if (files.Count > 1)
            {
                content.Children.Add(new TextBlock { Text = heading, Style = UiFactory.S(Res.TextStyle.SectionTitle) });
            }
            RenderAttributionFile(content, path);
        }
        var link = Link("Read the credits online", SupportCliLocator.AttributionUrl, "Read the picture credits online");
        link.Padding = new Thickness(0, 4, 0, 4);
        link.Margin = default;
        content.Children.Add(link);

        var dialog = new ContentDialog
        {
            XamlRoot = XamlRoot,
            Title = "Picture credits",
            Content = new ScrollViewer { Content = content, VerticalScrollBarVisibility = ScrollBarVisibility.Auto, MaxHeight = 460 },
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
                var heading = root.IsPack && root.Pack is { } pack ? $"{pack.Name} ({pack.License})" : "Built-in pictures";
                found.Add((heading, path));
            }
        }
        if (App.Catalog.Locations.BuiltIn is { } builtIn)
        {
            var path = Path.Combine(builtIn, "ATTRIBUTION.md");
            if (File.Exists(path) && seen.Add(Path.GetFullPath(path)))
            {
                found.Add(("Built-in pictures", path));
            }
        }
        return found;
    }

    /// <summary>The credits file's table as one entry per picture: name, then licence · author · source.</summary>
    private static void RenderAttributionFile(StackPanel target, string path)
    {
        string[] lines;
        try
        {
            lines = File.ReadAllLines(path);
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
        {
            target.Children.Add(new TextBlock { Text = "The credits file couldn't be read.", Style = UiFactory.S(Res.TextStyle.Caption) });
            return;
        }

        var rows = new List<string[]>();
        string[]? headers = null;
        foreach (var raw in lines)
        {
            // Only the table: the file's prose (catalog policy) is for contributors.
            var line = raw.Trim();
            if (!line.StartsWith('|', StringComparison.Ordinal) || !line.EndsWith('|', StringComparison.Ordinal))
            {
                continue;
            }
            var cells = line.Trim('|').Split('|').Select(c => c.Trim().Trim('`')).ToArray();
            if (cells.All(c => c.Length > 0 && c.All(ch => ch is '-' or ':')))
            {
                continue; // table separator row
            }
            if (headers is null)
            {
                headers = cells;
            }
            else
            {
                rows.Add(cells);
            }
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
            var title = Cell(nameIdx) is { Length: > 0 } n ? n : Cell(entryIdx);
            var meta = new[] { Cell(licenceIdx), Cell(authorIdx), Cell(artIdx), Cell(sourceIdx) }.Where(s => !string.IsNullOrWhiteSpace(s));
            var item = new StackPanel { Spacing = 1 };
            item.Children.Add(new TextBlock { Text = title, Style = UiFactory.S(Res.TextStyle.BodyStrong) });
            item.Children.Add(new TextBlock { Text = string.Join(" · ", meta), Style = UiFactory.S(Res.TextStyle.Caption), TextWrapping = TextWrapping.Wrap });
            list.Children.Add(item);
        }
        target.Children.Add(list);
    }

    // ------------------------------------------------------------------ formatting

    private static DateTimeOffset? TryParseTimestamp(string? raw) =>
        !string.IsNullOrWhiteSpace(raw)
            && DateTimeOffset.TryParse(raw, CultureInfo.InvariantCulture, DateTimeStyles.RoundtripKind, out var dto)
            ? dto
            : null;

    private static string? FormatTimestamp(string? raw) =>
        TryParseTimestamp(raw) is { } dto ? dto.ToLocalTime().ToString("g", CultureInfo.CurrentCulture) : null;
}
