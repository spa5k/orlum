// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Collections.Specialized;
using System.ComponentModel;
using Orlum.App.Services;
using Orlum.App.Views;
using Orlum.Client;
using Microsoft.UI;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media.Animation;
using Microsoft.UI.Xaml.Navigation;

namespace Orlum.App;

/// <summary>
/// The shell: Mica, title bar, a short sidebar (<see cref="NavigationModel"/>) with search on top, page messages, and
/// the Disconnected page in place of the page while the service is unavailable. Available to pages as <see cref="App.Shell"/>:
/// <list type="bullet">
/// <item><see cref="NavigateTo"/>: open a page by key, optionally one device on it and a section.</item>
/// <item><see cref="ShowMessage"/> / <see cref="ShowError"/> / <see cref="ReportMutation"/>: an InfoBar over the
/// current page (cleared when the page changes).</item>
/// <item><see cref="Announce"/>: a screen-reader announcement (profile switches, errors, connection changes).</item>
/// </list>
/// Closing is delegated to <see cref="App.OnMainWindowClosing"/>.
/// </summary>
public sealed partial class MainWindow : Window
{
    private const string DevCatalogKey = "dev:catalog";

    /// <summary>Page type for each page key (device kinds all use <see cref="DevicePage"/>).</summary>
    private static readonly Dictionary<string, Type> PagesByKey = new()
    {
        [NavKeys.Home] = typeof(HomePage),
        [NavKeys.Devices] = typeof(DevicesPage),
        [NavKeys.Health] = typeof(SystemHealthPage),
        [NavKeys.Lighting] = typeof(LightingPage),
        [NavKeys.Profiles] = typeof(ProfilesPage),
        [NavKeys.AddDevice] = typeof(AddDevicePage),
        [NavKeys.Settings] = typeof(SettingsPage),
    };

    private readonly Dictionary<string, object> _items = new(StringComparer.Ordinal);
    private readonly HashSet<DeviceItem> _watchedDevices = [];
    private bool _syncingSelection;
    private bool _wasConnected;
    private bool _closed;

    public MainWindow()
    {
        InitializeComponent();

        ExtendsContentIntoTitleBar = true;
        SetTitleBar(AppTitleBar);
        AppWindow.TitleBar.PreferredHeightOption = TitleBarHeightOption.Tall;
        AppWindow.SetIcon(Path.Combine(AppContext.BaseDirectory, "Assets", "Orlum.ico"));
        AppWindow.Resize(new Windows.Graphics.SizeInt32(1180, 800));
        if (AppWindow.Presenter is OverlappedPresenter presenter)
        {
            // Cards wrap and the sidebar folds away, so half a small screen is enough.
            presenter.PreferredMinimumWidth = 640;
            presenter.PreferredMinimumHeight = 480;
        }
        AppWindow.Closing += (sender, args) => App.Current.OnMainWindowClosing(sender, args);
        AppWindow.Changed += (_, args) =>
        {
            if (args.DidVisibilityChange || args.DidPresenterChange)
            {
                UpdateWindowVisible();
            }
        };
        // After Close the window still raises Activated (deactivated), but its AppWindow is gone and throws.
        Closed += (_, _) => _closed = true;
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
            Title = $"Orlum ({instanceText})";
        }

        App.Connection.PropertyChanged += OnConnectionChanged;
        App.Store.Devices.CollectionChanged += OnDevicesChanged;
        App.Store.Refreshed += (_, _) => RebuildNavigation();
        RebuildNavigation();
        UpdateConnectionState();

        NavigateTo(Views.CatalogTestPage.OpenAtStart ? new NavRequest(DevCatalogKey) : new NavRequest(NavKeys.Home));
    }

    /// <summary>Badge text when running against a test instance (ORLUM_INSTANCE), else null.</summary>
    public string? InstanceText => App.Connection.Instance is { } i ? $"instance: {i}" : null;

    /// <summary>Ask for a name and save the current lighting as a profile.</summary>
    public async void SaveCurrentAsProfile()
    {
        try
        {
            if (await Controls.ProfileNameDialog.SaveCurrentAsync(RootGrid) is { } saved
                && App.Store.Profiles.FirstOrDefault(p => p.Name == saved) is var profile)
            {
                Announce(profile is null ? "Profile saved" : $"Saved profile {ProfileService.DisplayName(profile)}");
            }
        }
        catch (Exception ex)
        {
            AppLog.Error("Saving the current profile", ex);
        }
    }

    /// <summary>The page currently shown (null before the first navigation).</summary>
    public Page? CurrentPage => ContentFrame.Content as Page;

    /// <summary>The search box at the top of the sidebar.</summary>
    public AutoSuggestBox Search => SearchBox;

    /// <summary>The sidebar items that exist right now (search indexes them).</summary>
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

    /// <summary>Open the page that shows <paramref name="device"/> (its own page, or System for this PC).</summary>
    public bool OpenDevice(DeviceItem device, string? section = null) =>
        NavigateTo(new NavRequest(NavKeys.PageFor(device.Kind), device.Id, section));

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
        return null;
    }

    private void OnNavSelectionChanged(NavigationView sender, NavigationViewSelectionChangedEventArgs args)
    {
        if (_syncingSelection || args.SelectedItem is not NavigationViewItem { Tag: string key })
        {
            return;
        }
        NavigateTo(new NavRequest(key));
    }

    /// <summary>The selected item again: from a device's page, "Devices" goes back to the list.</summary>
    private void OnNavItemInvoked(NavigationView sender, NavigationViewItemInvokedEventArgs args)
    {
        if (args.InvokedItemContainer is NavigationViewItem { Tag: string key }
            && ContentFrame.Content is ShellPage page && page.Request.Key != key && NavKeys.ParentOf(page.Request.Key) == key)
        {
            NavigateTo(new NavRequest(key));
        }
    }

    private void OnTitleBarBackRequested(TitleBar sender, object args) => App.Navigation.GoBack();

    private void OnTitleBarPaneToggleRequested(TitleBar sender, object args) => NavView.IsPaneOpen = !NavView.IsPaneOpen;

    private void OnFrameNavigated(object sender, NavigationEventArgs e)
    {
        AppTitleBar.IsBackButtonEnabled = ContentFrame.CanGoBack;
        ClearMessages();
        // The page learns its request only after this event.
        SyncSelection(e.Parameter as NavRequest);
    }

    /// <summary>Select the sidebar item the current page belongs to (without navigating again).</summary>
    private void SyncSelection(NavRequest? request = null)
    {
        string? key = ContentFrame.Content switch
        {
            ShellPage p => NavKeys.ParentOf((request ?? p.Request).Key),
            CatalogTestPage => DevCatalogKey,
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

    // ------------------------------------------------------------------ sidebar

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
        foreach (var entry in entries)
        {
            (entry.Group == NavGroup.Footer ? footer : menu).Add(Item(entry.Key, entry.Title, entry.Glyph));
        }

        if (CatalogTestPage.IsDevEnabled)
        {
            footer.Insert(0, Item(DevCatalogKey, "Developer: catalog", "\uE943"));
        }

        Reconcile(NavView.MenuItems, menu);
        Reconcile(NavView.FooterMenuItems, footer);
        PauseSidebar();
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

    // ------------------------------------------------------------------ narrow windows and shortcuts

    /// <summary>On a narrow window the sidebar hides behind a button in the title bar.</summary>
    private void OnNavDisplayModeChanged(NavigationView sender, NavigationViewDisplayModeChangedEventArgs args) =>
        AppTitleBar.IsPaneToggleButtonVisible = args.DisplayMode != NavigationViewDisplayMode.Expanded;

    private void OnProfilesAccelerator(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        if (App.Connection.IsConnected)
        {
            // "profiles": the page puts keyboard focus on the profile that is on, so one can be chosen at once.
            args.Handled = NavigateTo(new NavRequest(NavKeys.Profiles, Section: "profiles"));
        }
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
    public void ShowError(string title, OrlumException ex) =>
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
        // Raise from an element that is in the UI Automation tree: a Grid has no automation peer, so a notification
        // "from" RootGrid was never raised. Prefer the focused element (where the screen reader is), else the shell.
        AutomationPeer? peer = null;
        if (RootGrid.XamlRoot is { } root && FocusManager.GetFocusedElement(root) is UIElement focused)
        {
            peer = FrameworkElementAutomationPeer.FromElement(focused) ?? FrameworkElementAutomationPeer.CreatePeerForElement(focused);
        }
        peer ??= FrameworkElementAutomationPeer.FromElement(NavView) ?? FrameworkElementAutomationPeer.CreatePeerForElement(NavView);
        peer?.RaiseNotificationEvent(AutomationNotificationKind.ActionCompleted,
            AutomationNotificationProcessing.ImportantMostRecent, text, "OrlumAnnouncement");
    }

    // ------------------------------------------------------------------ window state

    private void UpdateWindowVisible()
    {
        if (_closed)
        {
            return;
        }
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
        var shown = c.IsConnected ? Visibility.Visible : Visibility.Collapsed;
        ContentFrame.Visibility = shown;
        MessagesPanel.Visibility = shown;
        DisconnectedView.Visibility = c.IsConnected ? Visibility.Collapsed : Visibility.Visible;
        PauseSidebar();

        if (c.IsConnected != _wasConnected)
        {
            _wasConnected = c.IsConnected;
            Announce(c.IsConnected ? "Connected to the Orlum service" : "Lost the connection to the Orlum service");
        }
    }

    /// <summary>While the service is unavailable the sidebar stays in place, its items and search paused.</summary>
    private void PauseSidebar()
    {
        var enabled = App.Connection.IsConnected;
        SearchBox.IsEnabled = enabled;
        foreach (var item in NavView.MenuItems.Concat(NavView.FooterMenuItems).OfType<NavigationViewItem>())
        {
            item.IsEnabled = enabled;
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
