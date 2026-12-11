// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Lightsmith.App.ViewModels;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Navigation;

namespace Lightsmith.App.Views;

/// <summary>Device detail (stub). Navigated to with the device id string: <c>App.Navigation.NavigateToDevice(id)</c>.</summary>
public sealed partial class DeviceDetailPage : Page
{
    public DeviceDetailPage() => InitializeComponent();

    public DeviceDetailViewModel ViewModel { get; } = new();

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        if (e.Parameter is string id)
        {
            ViewModel.Load(id);
        }
    }
}
