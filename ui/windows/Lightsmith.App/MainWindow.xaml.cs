// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using System.Collections.Specialized;
using System.ComponentModel;
using Lightsmith.App.Services;
using Lightsmith.App.Views;
using Lightsmith.Client;
using Microsoft.UI;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media.Animation;
using Microsoft.UI.Xaml.Navigation;

namespace Lightsmith.App;

/// <summary>
/// The shell (task 3.2): Mica, custom title bar, a navigation pane built from the connected devices (design D2,
/// <see cref="NavigationModel"/>), the scene switcher (design D3), page messages, and the Disconnected page while
/// the service is unavailable. Available to pages as <see cref="App.Shell"/>:
/// <list type="bullet">
/// <item><see cref="NavigateTo"/>: open a page by key, optionally one device on it and a section.</item>
/// <item><see cref="ShowMessage"/> / <see cref="ShowError"/> / <see cref="ReportMutation"/>: an InfoBar over the
/// current page (cleared when the page changes).</item>
/// <item><see cref="Announce"/>: a screen-reader announcement (scene switches, errors, connection changes).</item>
/// </list>
/// Closing is delegated to <see cref="App.OnMainWindowClosing"/>.
/// </summary>
public sealed partial class MainWindow : Window
{
    private const string ClassicKey = "classic";
    private const string DevCatalogKey = "dev:catalog";
    private const string DevCoolingKey = "dev:cooling";

    /// <summary>Page type for each page key (device kinds all use <see cref="DevicePage"/>).</summary>
    private static readonly Dictionary<string, Type> PagesByKey = new()
    {
        [NavKeys.Home] = typeof(HomePage),
        [NavKeys.Cooling] = typeof(CoolingLightsPage),
        [NavKeys.Health] = typeof(SystemHealthPage),
        [NavKeys.Lighting] = typeof(LightingPage),
        [NavKeys.Scenes] = typeof(ScenesPage),
        [NavKeys.AddDevice] = typeof(AddDevicePage),
        [NavKeys.Settings] = typeof(SettingsPage),
    };

    /// <summary>The old pages, reachable under "Classic" until task 7.1 removes them.</summary>
    private static readonly (string Key, string Title, string Glyph, Type Page)[] ClassicPages =
    [
        ("classic:devices", "Devices", "", typeof(DevicesPage)),
        ("classic:effects", "Effects", "", typeof(EffectsPage)),
        ("classic:profiles", "Profiles", "", typeof(ProfilesPage)),
        ("classic:status", "Status & settings", "", typeof(StatusPage)),
    ];

    private readonly Dictionary<string, object> _items = new(StringComparer.Ordinal);
    private readonly HashSet<DeviceItem> _watchedDevices = [];
    private bool _syncingSelection;
    private bool _wasConnected;

    public MainWindow()
    {
        InitializeComponent();

        ExtendsContentIntoTitleBar = true;
        SetTitleBar(AppTitleBar);
        AppWindow.TitleBar.PreferredHeightOption = TitleBarHeightOption.Tall;
        AppWindow.SetIcon(Path.Combine(AppContext.BaseDirectory, "Assets", "Lightsmith.ico"));
        AppWindow.Resize(new Windows.Graphics.SizeInt32(1180, 800));
        if (AppWindow.Presenter is OverlappedPresenter presenter)
        {
            // Design D11: usable down to 960 × 640.
            presenter.PreferredMinimumWidth = 960;
            presenter.PreferredMinimumHeight = 640;
        }
        AppWindow.Closing += (sender, args) => App.Current.OnMainWindowClosing(sender, args);
        AppWindow.Changed += (_, args) =>
        {
            if (args.DidVisibilityChange || args.DidPresenterChange)
            {
                UpdateWindowVisible();
            }
        };
        VisibilityChanged += (_, _) => UpdateWindowVisible();
        Activated += (_, _) => UpdateWindowVisible();

        App.Shell = this;
        App.Navigation = new NavigationService(ContentFrame);

        RootGrid.ActualThemeChanged += (_, _) => UpdateCaptionButtons();
        UpdateCaptionButtons();
        ApplyTheme(App.Settings.Current.Theme);
        App.Settings.Changed += (_, s) => DispatcherQueue.TryEnqueue(() => ApplyTheme(s.Theme));

        if (InstanceText is { } instanceText)
        {
            InstanceBadgeText.Text = instanceText;
            InstanceBadge.Visibility = Visibility.Visible;
            Title = $"Lightsmith ({instanceText})";
        }

        App.Connection.PropertyChanged += OnConnectionChanged;
        App.Store.Devices.CollectionChanged += OnDevicesChanged;
        App.Store.Refreshed += (_, _) => RebuildNavigation();
        RebuildNavigation();
        UpdateConnectionState();

        NavigateTo(Views.CatalogTestPage.OpenAtStart ? new NavRequest(DevCatalogKey) : new NavRequest(NavKeys.Home));
    }

    /// <summary>Badge text when running against a test instance (LIGHTSMITH_INSTANCE), else null.</summary>
    public string? InstanceText => App.Connection.Instance is { } i ? $"instance: {i}" : null;

    /// <summary>The page currently shown (null before the first navigation).</summary>
    public Page? CurrentPage => ContentFrame.Content as Page;

    /// <summary>The navigation pane's search box (task 4.11 wires it up).</summary>
    public AutoSuggestBox Search => SearchBox;

    /// <summary>The sidebar items that exist right now (search indexes them, task 4.11).</summary>
    public IReadOnlyList<NavEntry> CurrentEntries { get; private set; } = [];

    // ------------------------------------------------------------------ navigation

    /// <summary>
    /// Open a page. When the page is already showing for the same device, only scroll to the section
    /// (<see cref="ShellPage.ApplyRequest"/>); otherwise navigate (the page receives <paramref name="request"/>).
    /// </summary>
    public bool NavigateTo(NavRequest request)
    {
        var type = PageTypeFor(request.Key);
        if (type is null)
        {
            return false;
        }
        if (ContentFrame.Content is ShellPage current && current.Request.Key == request.Key
            && (request.DeviceId is null || request.DeviceId == current.Request.DeviceId))
        {
            current.ApplyRequest(request with { DeviceId = request.DeviceId ?? current.Request.DeviceId });
            SyncSelection();
            return true;
        }
        NavigationTransitionInfo transition = PreviewTimer.AnimationsEnabled
            ? new EntranceNavigationTransitionInfo()
            : new SuppressNavigationTransitionInfo();
        return ContentFrame.Navigate(type, request, transition);
    }

    /// <summary>Open the page that shows <paramref name="device"/> (its kind page, Cooling &amp; lights or System health).</summary>
    public bool OpenDevice(DeviceItem device, string? section = null)
    {
        var key = device.Kind switch
        {
            _ when NavigationModel.CoolingKinds.Contains(device.Kind) => NavKeys.Cooling,
            DeviceKinds.System => NavKeys.Health,
            _ => NavKeys.ForKind(device.Kind),
        };
        return NavigateTo(new NavRequest(key, device.Id, section));
    }

    private static Type? PageTypeFor(string key)
    {
        if (PagesByKey.TryGetValue(key, out var t))
        {
            return t;
        }
        if (NavKeys.KindOf(key) is not null)
        {
            return typeof(DevicePage);
        }
        if (key == DevCatalogKey)
        {
            return typeof(CatalogTestPage);
        }
        if (key == DevCoolingKey)
        {
            return typeof(CoolingLightsPage);
        }
        return ClassicPages.FirstOrDefault(c => c.Key == key).Page;
    }

    private void OnNavSelectionChanged(NavigationView sender, NavigationViewSelectionChangedEventArgs args)
    {
        if (_syncingSelection || args.SelectedItem is not NavigationViewItem { Tag: string key })
        {
            return;
        }
        if (key == DevCoolingKey)
        {
            // Developer item: Cooling & lights for the first lighting device (virtual daemons have no motherboard).
            var dev = App.Store.Devices.FirstOrDefault(d => d.Zones.Count > 0 && d.Kind == DeviceKinds.LedStrip)
                ?? App.Store.Devices.FirstOrDefault(d => d.Zones.Count > 0);
            NavigateTo(new NavRequest(DevCoolingKey, dev?.Id));
            return;
        }
        NavigateTo(new NavRequest(key));
    }

    private void OnNavBackRequested(NavigationView sender, NavigationViewBackRequestedEventArgs args) => App.Navigation.GoBack();

    private void OnFrameNavigated(object sender, NavigationEventArgs e)
    {
        NavView.IsBackEnabled = ContentFrame.CanGoBack;
        ClearMessages();
        SyncSelection();
    }

    /// <summary>Select the sidebar item of the current page (without navigating again).</summary>
    private void SyncSelection()
    {
        string? key = ContentFrame.Content switch
        {
            ShellPage p => p.Request.Key,
            DeviceDetailPage => "classic:devices",
            Page p => ClassicPages.FirstOrDefault(c => c.Page == p.GetType()).Key
                ?? (p is CatalogTestPage ? DevCatalogKey : null),
            _ => null,
        };
        var item = key is not null && _items.TryGetValue(key, out var o) ? o as NavigationViewItem : null;
        if (!ReferenceEquals(NavView.SelectedItem, item))
        {
            _syncingSelection = true;
            NavView.SelectedItem = item;
            _syncingSelection = false;
        }
    }

    // ------------------------------------------------------------------ sidebar built from devices (design D2)

    private void OnDevicesChanged(object? sender, NotifyCollectionChangedEventArgs e) => RebuildNavigation();

    private void OnWatchedDeviceChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName is nameof(DeviceItem.Summary))
        {
            RebuildNavigation();
        }
    }

    /// <summary>Reconcile the pane with <see cref="NavigationModel.Build"/>: items keep their order and identity.</summary>
    private void RebuildNavigation()
    {
        // Follow kind/zone changes of every device (device.changed can add zones).
        var current = App.Store.Devices.ToHashSet();
        foreach (var gone in _watchedDevices.Where(d => !current.Contains(d)).ToList())
        {
            gone.PropertyChanged -= OnWatchedDeviceChanged;
            _watchedDevices.Remove(gone);
        }
        foreach (var added in current.Where(d => _watchedDevices.Add(d)))
        {
            added.PropertyChanged += OnWatchedDeviceChanged;
        }

        var entries = NavigationModel.Build(App.Store.Devices.Select(d => (d.Kind, d.Zones.Count > 0)));
        CurrentEntries = entries;
        var menu = new List<object>();
        var footer = new List<object>();
        NavGroup? lastGroup = null;
        foreach (var entry in entries)
        {
            if (entry.Group != lastGroup)
            {
                switch (entry.Group)
                {
                    case NavGroup.Devices:
                        menu.Add(Header("hdr:devices", "Devices"));
                        break;
                    case NavGroup.ThisPc:
                        menu.Add(Header("hdr:thispc", "This PC"));
                        break;
                    case NavGroup.Lighting:
                        menu.Add(Separator("sep:lighting"));
                        break;
                }
                lastGroup = entry.Group;
            }
            var item = Item(entry.Key, entry.Title, entry.Glyph);
            (entry.Group == NavGroup.Footer ? footer : menu).Add(item);
        }

        menu.Add(Separator("sep:classic"));
        var classic = Item(ClassicKey, "Classic pages", Glyphs.Classic);
        classic.SelectsOnInvoked = false;
        ToolTipService.SetToolTip(classic, "The previous pages, kept while the new ones are finished");
        if (classic.MenuItems.Count == 0)
        {
            foreach (var (key, title, glyph, _) in ClassicPages)
            {
                classic.MenuItems.Add(Item(key, title, glyph));
            }
        }
        menu.Add(classic);

        if (CatalogTestPage.IsDevEnabled)
        {
            footer.Insert(0, Item(DevCoolingKey, "Developer: Cooling & lights", ""));
            footer.Insert(0, Item(DevCatalogKey, "Developer: catalog", ""));
        }

        Reconcile(NavView.MenuItems, menu);
        Reconcile(NavView.FooterMenuItems, footer);
        SyncSelection();
    }

    /// <summary>Make <paramref name="target"/> equal <paramref name="desired"/> with minimal inserts/removes (no reordering of survivors).</summary>
    private static void Reconcile(IList<object> target, List<object> desired)
    {
        for (var i = target.Count - 1; i >= 0; i--)
        {
            if (!desired.Contains(target[i]))
            {
                target.RemoveAt(i);
            }
        }
        for (var i = 0; i < desired.Count; i++)
        {
            if (i < target.Count && ReferenceEquals(target[i], desired[i]))
            {
                continue;
            }
            var at = target.IndexOf(desired[i]);
            if (at >= 0)
            {
                target.RemoveAt(at);
            }
            target.Insert(i, desired[i]);
        }
    }

    private NavigationViewItem Item(string key, string title, string glyph)
    {
        if (_items.TryGetValue(key, out var o) && o is NavigationViewItem existing)
        {
            existing.Content = title;
            return existing;
        }
        var item = new NavigationViewItem { Content = title, Tag = key, Icon = new FontIcon { Glyph = glyph } };
        AutomationProperties.SetName(item, title);
        _items[key] = item;
        return item;
    }

    private NavigationViewItemHeader Header(string key, string title)
    {
        if (_items.TryGetValue(key, out var o) && o is NavigationViewItemHeader h)
        {
            return h;
        }
        var header = new NavigationViewItemHeader { Content = title };
        AutomationProperties.SetHeadingLevel(header, AutomationHeadingLevel.Level2);
        _items[key] = header;
        return header;
    }

    private NavigationViewItemSeparator Separator(string key)
    {
        if (_items.TryGetValue(key, out var o) && o is NavigationViewItemSeparator s)
        {
            return s;
        }
        var sep = new NavigationViewItemSeparator();
        _items[key] = sep;
        return sep;
    }

    // ------------------------------------------------------------------ scene switcher in the pane

    private void OnPaneChanged(NavigationView sender, object args) => UpdateSwitcherCompact();

    private void OnNavDisplayModeChanged(NavigationView sender, NavigationViewDisplayModeChangedEventArgs args) => UpdateSwitcherCompact();

    private void UpdateSwitcherCompact() =>
        DispatcherQueue.TryEnqueue(() => SceneSwitcher.IsCompact = !NavView.IsPaneOpen);

    private void OnSceneSwitcherAccelerator(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        if (!App.Connection.IsConnected)
        {
            return;
        }
        args.Handled = true;
        if (NavView.DisplayMode == NavigationViewDisplayMode.Minimal && !NavView.IsPaneOpen)
        {
            NavView.IsPaneOpen = true;
        }
        SceneSwitcher.Open();
    }

    /// <summary>F6 moves focus between the navigation pane and the page (design D11).</summary>
    private void OnF6Accelerator(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        if (!App.Connection.IsConnected)
        {
            return;
        }
        args.Handled = true;
        var focused = FocusManager.GetFocusedElement(RootGrid.XamlRoot) as DependencyObject;
        if (IsWithin(focused, ContentFrame) || IsWithin(focused, MessagesPanel))
        {
            if (NavView.SelectedItem is NavigationViewItem selected && selected.Focus(FocusState.Keyboard))
            {
                return;
            }
            SearchBox.Focus(FocusState.Keyboard);
        }
        else if (FocusManager.FindFirstFocusableElement(ContentFrame) is Control first)
        {
            first.Focus(FocusState.Keyboard);
        }
    }

    private static bool IsWithin(DependencyObject? node, DependencyObject ancestor)
    {
        for (var n = node; n is not null; n = Microsoft.UI.Xaml.Media.VisualTreeHelper.GetParent(n))
        {
            if (ReferenceEquals(n, ancestor))
            {
                return true;
            }
        }
        return false;
    }

    // ------------------------------------------------------------------ messages and announcements

    /// <summary>
    /// Show an InfoBar over the current page. A message with the same <paramref name="key"/> (default: the title)
    /// replaces the previous one. Messages are cleared when the page changes. InfoBars announce themselves.
    /// </summary>
    public void ShowMessage(InfoBarSeverity severity, string title, string message, string? key = null)
    {
        key ??= title;
        foreach (var old in MessagesPanel.Children.OfType<InfoBar>().Where(b => (string?)b.Tag == key).ToList())
        {
            MessagesPanel.Children.Remove(old);
        }
        var bar = new InfoBar
        {
            Severity = severity,
            Title = title,
            Message = message,
            IsOpen = true,
            IsClosable = true,
            Tag = key,
        };
        bar.Closed += (s, _) => MessagesPanel.Children.Remove((UIElement)s);
        MessagesPanel.Children.Add(bar);
        while (MessagesPanel.Children.Count > 3)
        {
            MessagesPanel.Children.RemoveAt(0);
        }
    }

    /// <summary>Show a failed call in plain words: the daemon's message and, when present, its hint.</summary>
    public void ShowError(string title, LightsmithException ex) =>
        ShowMessage(InfoBarSeverity.Error, title, string.IsNullOrWhiteSpace(ex.Hint) ? ex.Message : $"{ex.Message}\n{ex.Hint}");

    /// <summary>
    /// Report a lighting change's per-device outcomes: nothing when it worked; a message naming the devices that
    /// failed, or that were skipped (they keep their current look), otherwise.
    /// </summary>
    public void ReportMutation(MutationResult result, string action)
    {
        var failed = result.Devices.Where(d => d.Outcome == Outcome.Failed).ToList();
        var skipped = result.Devices.Where(d => d.Outcome == Outcome.Skipped).ToList();
        if (failed.Count == 0 && skipped.Count == 0)
        {
            return;
        }
        string Name(DeviceOutcome o) => App.Store.FindDevice(o.Id)?.Name ?? o.Id;
        var lines = failed.Select(f => $"{Name(f)}: {f.Message ?? "it did not respond"}")
            .Concat(skipped.Select(s => $"{Name(s)} keeps its current look{(string.IsNullOrEmpty(s.Message) ? "" : $" ({s.Message})")}"));
        ShowMessage(failed.Count > 0 ? InfoBarSeverity.Error : InfoBarSeverity.Informational,
            failed.Count > 0 ? $"{action}: not every device changed" : $"{action}: some devices can't do this",
            string.Join("\n", lines), key: action);
    }

    private void ClearMessages() => MessagesPanel.Children.Clear();

    /// <summary>Have Narrator (and other screen readers) read <paramref name="text"/> now (a live announcement).</summary>
    public void Announce(string text)
    {
        var peer = FrameworkElementAutomationPeer.FromElement(RootGrid) ?? FrameworkElementAutomationPeer.CreatePeerForElement(RootGrid);
        peer?.RaiseNotificationEvent(AutomationNotificationKind.ActionCompleted,
            AutomationNotificationProcessing.ImportantMostRecent, text, "LightsmithAnnouncement");
    }

    // ------------------------------------------------------------------ window state

    private void UpdateWindowVisible()
    {
        var minimized = AppWindow.Presenter is OverlappedPresenter { State: OverlappedPresenterState.Minimized };
        App.SetWindowVisible(AppWindow.IsVisible && !minimized);
    }

    private void ApplyTheme(AppThemePreference theme) =>
        RootGrid.RequestedTheme = theme switch
        {
            AppThemePreference.Light => ElementTheme.Light,
            AppThemePreference.Dark => ElementTheme.Dark,
            _ => ElementTheme.Default,
        };

    private void OnConnectionChanged(object? sender, PropertyChangedEventArgs e) => UpdateConnectionState();

    private void UpdateConnectionState()
    {
        var c = App.Connection;
        NavView.Visibility = c.IsConnected ? Visibility.Visible : Visibility.Collapsed;
        DisconnectedView.Visibility = c.IsConnected ? Visibility.Collapsed : Visibility.Visible;

        var (key, text) = c.IsConnected
            ? ("SystemFillColorSuccessBrush", $"Connected · v{c.Hello?.DaemonVersion}")
            : c.IsConnecting
                ? ("SystemFillColorCautionBrush", "Connecting…")
                : ("SystemFillColorCriticalBrush", "Disconnected");
        ConnectionDot.Fill = (Microsoft.UI.Xaml.Media.Brush)Application.Current.Resources[key];
        ConnectionText.Text = text;

        if (c.IsConnected != _wasConnected)
        {
            _wasConnected = c.IsConnected;
            Announce(c.IsConnected ? "Connected to the Lightsmith service" : "Lost the connection to the Lightsmith service");
        }
    }

    private void UpdateCaptionButtons()
    {
        var tb = AppWindow.TitleBar;
        var dark = RootGrid.ActualTheme == ElementTheme.Dark;
        tb.ButtonBackgroundColor = Colors.Transparent;
        tb.ButtonInactiveBackgroundColor = Colors.Transparent;
        tb.ButtonForegroundColor = dark ? Colors.White : Colors.Black;
        tb.ButtonHoverForegroundColor = dark ? Colors.White : Colors.Black;
        tb.ButtonHoverBackgroundColor = dark ? Windows.UI.Color.FromArgb(0x15, 0xff, 0xff, 0xff) : Windows.UI.Color.FromArgb(0x10, 0, 0, 0);
        tb.ButtonInactiveForegroundColor = Colors.Gray;
    }
}
