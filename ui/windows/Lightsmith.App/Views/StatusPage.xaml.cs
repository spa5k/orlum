// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Lightsmith.App.ViewModels;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Navigation;

namespace Lightsmith.App.Views;

/// <summary>Status and Settings page (task 4.6): daemon status, warnings, conflicts, clients, recent changes, autostart.</summary>
public sealed partial class StatusPage : Page
{
    private readonly DispatcherQueueTimer _refreshTimer;

    public StatusPage()
    {
        InitializeComponent();
        _refreshTimer = DispatcherQueue.GetForCurrentThread().CreateTimer();
        _refreshTimer.Interval = TimeSpan.FromSeconds(5);
        _refreshTimer.IsRepeating = true;
        _refreshTimer.Tick += OnRefreshTick;
    }

    public StatusViewModel ViewModel { get; } = new();

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        ViewModel.ReloadAutostartState();
        App.Connection.Connected += OnConnectionRestored;
        _ = ViewModel.RefreshAsync();
        _refreshTimer.Start();
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        base.OnNavigatedFrom(e);
        _refreshTimer.Stop();
        App.Connection.Connected -= OnConnectionRestored;
    }

    private void OnRefreshTick(DispatcherQueueTimer sender, object args) => _ = ViewModel.RefreshAsync();

    private void OnConnectionRestored(object? sender, EventArgs e) => _ = ViewModel.RefreshAsync();

    private void OnStartWithWindowsToggled(object sender, RoutedEventArgs e)
    {
        if (sender is ToggleSwitch toggle && toggle.IsOn != ViewModel.StartWithWindows)
        {
            ViewModel.SetStartWithWindows(toggle.IsOn);
        }
    }
}
