// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Lightsmith.App.Services;
using Lightsmith.App.ViewModels;
using Microsoft.UI.Xaml.Controls;

namespace Lightsmith.App.Views;

/// <summary>Devices page (stub list; task 4.1 builds the card grid). See <see cref="DevicesViewModel"/>.</summary>
public sealed partial class DevicesPage : Page
{
    public DevicesPage() => InitializeComponent();

    public DevicesViewModel ViewModel { get; } = new();

    private void OnDeviceClick(object sender, ItemClickEventArgs e)
    {
        if (e.ClickedItem is DeviceItem item)
        {
            App.Navigation.NavigateToDevice(item.Id);
        }
    }
}
