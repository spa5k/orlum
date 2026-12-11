// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Lightsmith.App.Converters;
using Lightsmith.App.Services;
using Lightsmith.App.ViewModels;
using Lightsmith.Client;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;

namespace Lightsmith.App.Views;

/// <summary>Devices page (task 4.1): responsive card grid with live updates, rescan, and quick off.</summary>
public sealed partial class DevicesPage : Page
{
    public DevicesPage() => InitializeComponent();

    public DevicesViewModel ViewModel { get; } = new();

    public static string FormatVendorKind(string? vendor, string? kind)
    {
        var kindText = DeviceKindToTextConverter.Text(kind);
        return string.IsNullOrWhiteSpace(vendor) ? kindText : $"{vendor} · {kindText}";
    }

    public static string FormatZonesSummary(IReadOnlyList<ZoneSummary>? zones)
    {
        if (zones is null || zones.Count == 0)
        {
            return "No zones";
        }
        var leds = 0;
        for (var i = 0; i < zones.Count; i++)
        {
            leds += zones[i].LedCount;
        }
        var zoneText = zones.Count == 1 ? "1 zone" : $"{zones.Count} zones";
        var ledText = leds == 1 ? "1 LED" : $"{leds} LEDs";
        return $"{zoneText} · {ledText}";
    }

    private void OnCardTapped(object sender, TappedRoutedEventArgs e)
    {
        if (sender is FrameworkElement { Tag: DeviceItem item })
        {
            App.Navigation.NavigateToDevice(item.Id);
        }
    }

    private void OnCardPointerEntered(object sender, PointerRoutedEventArgs e)
    {
        if (sender is Border border && Application.Current.Resources.TryGetValue("CardBackgroundFillColorSecondaryBrush", out var brushObj) && brushObj is Brush brush)
        {
            border.Background = brush;
        }
    }

    private void OnCardPointerExited(object sender, PointerRoutedEventArgs e)
    {
        if (sender is Border border)
        {
            border.ClearValue(Border.BackgroundProperty);
        }
    }

    private void OnQuickOffTapped(object sender, TappedRoutedEventArgs e) => e.Handled = true;

    private async void OnQuickOffClick(object sender, RoutedEventArgs e)
    {
        if (sender is FrameworkElement { Tag: DeviceItem item })
        {
            await ViewModel.TurnDeviceOffAsync(item);
        }
    }
}
