// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Collections.Specialized;
using Orlum.App.Controls;
using Orlum.App.Services;
using Orlum.Client;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Navigation;

namespace Orlum.App.Views;

/// <summary>
/// Everything connected, like Windows Settings' Bluetooth &amp; devices: Add a device on top, then one card per device
/// that opens its page (memory sticks are one card, because they share a page).
/// </summary>
public sealed partial class DevicesPage : ShellPage
{
    private readonly PageScaffold _layout = new() { Title = "Devices" };
    private readonly SettingsGroup _list = new();
    private readonly HashSet<DeviceItem> _watched = [];

    public DevicesPage()
    {
        var add = new Button { Content = "Add device" };
        add.Click += (_, _) => App.Shell.NavigateTo(new NavRequest(NavKeys.AddDevice));
        AutomationProperties.SetName(_list, "Connected devices");
        var body = new StackPanel();
        body.Children.Add(new SettingsRow
        {
            Header = "Add a device",
            Description = "Look again for devices, or get help with one that isn't listed",
            Glyph = Glyphs.Add,
            Content = add,
        });
        body.Children.Add(new SectionHeader { Title = "Connected" });
        body.Children.Add(_list);
        _layout.Body = body;
        Content = _layout;
    }

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        App.Store.Devices.CollectionChanged += OnDevicesChanged;
        App.Properties.ValuesChanged += OnValuesChanged;
        Rebuild();
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        base.OnNavigatedFrom(e);
        App.Store.Devices.CollectionChanged -= OnDevicesChanged;
        App.Properties.ValuesChanged -= OnValuesChanged;
        foreach (var d in _watched)
        {
            d.PropertyChanged -= OnDeviceChanged;
        }
        _watched.Clear();
    }

    private void OnDevicesChanged(object? sender, NotifyCollectionChangedEventArgs e) => Rebuild();

    private void OnDeviceChanged(object? sender, System.ComponentModel.PropertyChangedEventArgs e)
    {
        if (e.PropertyName is nameof(DeviceItem.Summary))
        {
            Rebuild();
        }
    }

    private void OnValuesChanged(object? sender, PropertyValuesChangedEventArgs e)
    {
        foreach (var row in _list.Items.OfType<SettingsRow>().Where(r => r.Tag is DeviceItem d && d.Id == e.DeviceId))
        {
            row.Description = Line((DeviceItem)row.Tag, 1);
        }
    }

    private void Rebuild()
    {
        foreach (var d in App.Store.Devices.Where(d => _watched.Add(d)))
        {
            d.PropertyChanged += OnDeviceChanged;
        }
        _list.Items.Clear();
        var shown = App.Store.Devices.Where(d => d.Kind != DeviceKinds.System)
            .OrderBy(d => NavigationModel.KindOrder(d.Kind))
            .GroupBy(d => NavigationModel.GroupedKinds.Contains(d.Kind) ? d.Kind : d.Id);
        foreach (var group in shown)
        {
            var device = group.First();
            var count = group.Count();
            var name = NavigationModel.GroupedKinds.Contains(device.Kind) ? NavigationModel.KindTitle(device.Kind) : device.Name;
            var row = SettingsRow.Link(name, Line(device, count), NavigationModel.KindGlyph(device.Kind), () => App.Shell.OpenDevice(device));
            row.Tag = device;
            _list.Items.Add(row);
        }
    }

    private static string Line(DeviceItem device, int count)
    {
        var parts = new List<string> { NavigationModel.KindTitle(device.Kind), DeviceNotice.StatusWords(device.Status, device.Kind, device.Id) };
        if (count > 1)
        {
            parts[0] = $"{count} sticks";
        }
        if (App.Properties.GetEntry(device.Id, PropertyIds.BatteryLevel) is { Reading: { } battery })
        {
            parts.Add($"Battery {battery}");
        }
        return string.Join(" · ", parts);
    }
}
