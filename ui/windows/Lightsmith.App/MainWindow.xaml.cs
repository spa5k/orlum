// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using System.ComponentModel;
using Lightsmith.App.Services;
using Lightsmith.App.Views;
using Microsoft.UI;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Navigation;

namespace Lightsmith.App;

/// <summary>
/// Main window: Mica, custom title bar, NavigationView shell, and the Disconnected page while the service
/// is unavailable. Closing is delegated to <see cref="App.OnMainWindowClosing"/>.
/// </summary>
public sealed partial class MainWindow : Window
{
    private static readonly Dictionary<string, Type> PagesByTag = new()
    {
        ["devices"] = typeof(DevicesPage),
        ["effects"] = typeof(EffectsPage),
        ["profiles"] = typeof(ProfilesPage),
        ["status"] = typeof(StatusPage),
        ["dev-catalog"] = typeof(CatalogTestPage),
    };

    public MainWindow()
    {
        InitializeComponent();

        ExtendsContentIntoTitleBar = true;
        SetTitleBar(AppTitleBar);
        AppWindow.TitleBar.PreferredHeightOption = TitleBarHeightOption.Tall;
        AppWindow.SetIcon(Path.Combine(AppContext.BaseDirectory, "Assets", "Lightsmith.ico"));
        AppWindow.Resize(new Windows.Graphics.SizeInt32(1180, 780));
        if (AppWindow.Presenter is OverlappedPresenter presenter)
        {
            presenter.PreferredMinimumWidth = 640;
            presenter.PreferredMinimumHeight = 480;
        }
        AppWindow.Closing += (sender, args) => App.Current.OnMainWindowClosing(sender, args);

        // Developer page (catalog and shared controls), only with LIGHTSMITH_UI_DEV=1.
        if (CatalogTestPage.IsDevEnabled)
        {
            NavView.FooterMenuItems.Insert(0, new NavigationViewItem
            {
                Content = "Developer: catalog",
                Tag = "dev-catalog",
                Icon = new FontIcon { Glyph = "\uE8B9" },
            });
        }

        App.Navigation = new NavigationService(ContentFrame);
        ContentFrame.Navigate(CatalogTestPage.OpenAtStart ? typeof(CatalogTestPage) : typeof(DevicesPage));

        RootGrid.ActualThemeChanged += (_, _) => UpdateCaptionButtons();
        UpdateCaptionButtons();

        if (InstanceText is { } instanceText)
        {
            InstanceBadgeText.Text = instanceText;
            InstanceBadge.Visibility = Visibility.Visible;
            Title = $"Lightsmith ({instanceText})";
        }

        App.Connection.PropertyChanged += OnConnectionChanged;
        UpdateConnectionState();
    }

    /// <summary>Badge text when running against a test instance (LIGHTSMITH_INSTANCE), else null.</summary>
    public string? InstanceText => App.Connection.Instance is { } i ? $"instance: {i}" : null;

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

    private void OnNavSelectionChanged(NavigationView sender, NavigationViewSelectionChangedEventArgs args)
    {
        if (args.SelectedItem is NavigationViewItem { Tag: string tag } && PagesByTag.TryGetValue(tag, out var page)
            && ContentFrame.CurrentSourcePageType != page)
        {
            App.Navigation.Navigate(page, null, args.RecommendedNavigationTransitionInfo);
        }
    }

    private void OnNavBackRequested(NavigationView sender, NavigationViewBackRequestedEventArgs args) => App.Navigation.GoBack();

    private void OnFrameNavigated(object sender, NavigationEventArgs e)
    {
        NavView.IsBackEnabled = ContentFrame.CanGoBack;
        // Keep the selected nav item in sync (the detail page belongs to Devices).
        var tag = e.SourcePageType == typeof(DeviceDetailPage)
            ? "devices"
            : PagesByTag.FirstOrDefault(kv => kv.Value == e.SourcePageType).Key;
        var item = NavView.MenuItems.Concat(NavView.FooterMenuItems)
            .OfType<NavigationViewItem>()
            .FirstOrDefault(i => (string)i.Tag == tag);
        if (item is not null && !ReferenceEquals(NavView.SelectedItem, item))
        {
            NavView.SelectedItem = item;
        }
    }
}
