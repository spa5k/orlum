// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Collections.Specialized;
using System.ComponentModel;
using Orlum.App.Controls;
using Orlum.App.Models;
using Orlum.App.Services;
using Orlum.App.Views.DevicePanels;
using Orlum.App.Views.Sections;
using Orlum.Client;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Navigation;

namespace Orlum.App.Views;

/// <summary>
/// A device kind page (task 4.4; design D4, D5, D6). One page class serves every kind: the request's key is
/// <c>device:&lt;kind&gt;</c>; with several devices of that kind a picker at the top chooses one. The page shows the
/// device's catalog picture (callouts bound to property values, the light preview at the catalog's positions), then
/// the sections <see cref="DeviceSectionPlanner"/> decides from real data, or the shared notice when there is
/// nothing to control. The sections come from one <see cref="IDevicePanel"/> per device kind (mouse, keyboard,
/// headset, graphics card, light strip, or the generic layout). Everything rebuilds live on <c>device.*</c>,
/// descriptor and capability changes.
/// </summary>
[System.Diagnostics.CodeAnalysis.SuppressMessage("Design", "CA1001", Justification = "WinUI never disposes pages; this page releases its disposables in OnNavigatedFrom.")]
public sealed partial class DevicePage : ShellPage
{
    private readonly DevicePanelMemory _memory;
    private DevicePanelContext? _build;
    private IDevicePanel? _panel;
    private PreviewTimer? _preview;
    private readonly PreviewFrame _frame = new();
    private readonly PreviewTextCache _previewText = new();
    private DeviceItem? _device;
    private string _kind = DeviceKinds.Other;
    private bool _pickerUpdating;
    private bool _heroLayoutHooked;
    private string? _signature;

    public DevicePage()
    {
        InitializeComponent();
        _memory = new DevicePanelMemory(new KeyboardKeyNames(DispatcherQueue, OnKeyNamesKnown, () => NavigationToken));
    }

    /// <summary>The device shown (null when no device of the kind is connected).</summary>
    public DeviceItem? Device => _device;

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        _kind = NavKeys.KindOf(Request.Key) ?? DeviceKinds.Other;
        PageLayout.Title = NavigationModel.KindTitle(_kind);
        _preview = new PreviewTimer(this, RenderPreview);

        App.Store.Devices.CollectionChanged += OnDevicesChanged;
        App.Properties.DescriptorsChanged += OnDescriptorsChanged;
        App.Properties.ValuesChanged += OnValuesChanged;
        App.Properties.PropertyRejected += OnPropertyRejected;
        App.Capabilities.Changed += OnCapabilitiesChanged;
        App.Store.PropertyChanged += OnStoreChanged;
        SelectDevice(Request.DeviceId);
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        base.OnNavigatedFrom(e);
        App.Store.Devices.CollectionChanged -= OnDevicesChanged;
        App.Properties.DescriptorsChanged -= OnDescriptorsChanged;
        App.Properties.ValuesChanged -= OnValuesChanged;
        App.Properties.PropertyRejected -= OnPropertyRejected;
        App.Capabilities.Changed -= OnCapabilitiesChanged;
        App.Store.PropertyChanged -= OnStoreChanged;
        Detach();
        _preview?.Dispose();
    }

    public override void ApplyRequest(NavRequest request)
    {
        if (request.DeviceId is { } id && id != _device?.Id)
        {
            SelectDevice(id);
        }
        base.ApplyRequest(request);
    }

    /// <summary>A section inside a panel's tab opens that tab first.</summary>
    public override bool NavigateToSection(string section) =>
        _panel?.NavigateToSection(section) == true || base.NavigateToSection(section);

    // ------------------------------------------------------------------ which device

    private List<DeviceItem> DevicesOfKind() => App.Store.Devices.Where(d => d.Kind == _kind).ToList();

    private void SelectDevice(string? id)
    {
        var devices = DevicesOfKind();
        var device = devices.FirstOrDefault(d => d.Id == id)
            ?? (_device is not null && devices.Contains(_device) ? _device : null)
            ?? devices.FirstOrDefault(d => d.Status == DeviceStatus.Ok)
            ?? devices.FirstOrDefault();
        if (!ReferenceEquals(device, _device))
        {
            Detach();
            _device = device;
            if (_device is not null)
            {
                _device.PropertyChanged += OnDeviceChanged;
            }
            _signature = null;
        }
        UpdatePicker(devices);
        Rebuild();
    }

    private void Detach()
    {
        if (_device is not null)
        {
            _device.PropertyChanged -= OnDeviceChanged;
        }
        TearDownPanel();
    }

    /// <summary>Dispose the shown panel and its build (bindings, lighting section).</summary>
    private void TearDownPanel()
    {
        _panel?.Dispose();
        _panel = null;
        _build?.Dispose();
        _build = null;
        HeroSide.Content = null;
    }

    private void UpdatePicker(List<DeviceItem> devices)
    {
        _pickerUpdating = true;
        // Only refill when the devices changed: clearing the items of an open or just-used ComboBox crashes XAML.
        var ids = DevicePicker.Items.OfType<ComboBoxItem>().Select(i => (string?)i.Tag).ToList();
        if (!ids.SequenceEqual(devices.Select(d => (string?)d.Id)))
        {
            DevicePicker.Items.Clear();
            foreach (var d in devices)
            {
                DevicePicker.Items.Add(new ComboBoxItem { Content = d.Name, Tag = d.Id });
            }
        }
        DevicePicker.SelectedIndex = devices.FindIndex(d => ReferenceEquals(d, _device));
        DevicePicker.Visibility = devices.Count > 1 ? Visibility.Visible : Visibility.Collapsed;
        AutomationProperties.SetName(DevicePicker, $"Which {NavigationModel.KindNoun(_kind)}");
        _pickerUpdating = false;
    }

    private void OnDevicePicked(object sender, SelectionChangedEventArgs e)
    {
        if (!_pickerUpdating && DevicePicker.SelectedItem is ComboBoxItem { Tag: string id })
        {
            // Rebuild after the ComboBox has finished its own selection change.
            DispatcherQueue.TryEnqueue(() => SelectDevice(id));
        }
    }

    private void OnDevicesChanged(object? sender, NotifyCollectionChangedEventArgs e) => SelectDevice(_device?.Id);

    private void OnDeviceChanged(object? sender, PropertyChangedEventArgs e)
    {
        switch (e.PropertyName)
        {
            case nameof(DeviceItem.Summary):
                Rebuild();
                break;
            case nameof(DeviceItem.Source) or nameof(DeviceItem.Brightness):
                if (_preview is not null)
                {
                    _preview.IsAnimated = EffectPreview.IsSourceAnimated(_device?.Source);
                    _preview.Invalidate();
                }
                UpdatePills();
                _panel?.UpdateLook();
                break;
        }
    }

    private void OnDescriptorsChanged(object? sender, string deviceId)
    {
        if (deviceId == _device?.Id)
        {
            Rebuild();
        }
    }

    private void OnCapabilitiesChanged(object? sender, EventArgs e) => Rebuild(force: true);

    /// <summary>A keyboard's key names arrived: draw it key by key.</summary>
    private void OnKeyNamesKnown(string deviceId)
    {
        if (_device?.Id == deviceId)
        {
            Rebuild(force: true);
        }
    }

    /// <summary>The lights panel names the scene that is on.</summary>
    private void OnStoreChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName == nameof(LightingStore.ActiveProfile))
        {
            _panel?.UpdateLook();
        }
    }

    private void OnValuesChanged(object? sender, PropertyValuesChangedEventArgs e)
    {
        if (e.DeviceId == _device?.Id)
        {
            UpdateCallouts();
            UpdatePills();
        }
    }

    private void OnPropertyRejected(object? sender, PropertyRejection r)
    {
        if (r.DeviceId != _device?.Id)
        {
            return;
        }
        var label = App.Properties.GetSpec(r.DeviceId, r.PropertyId) is { } spec
            ? PropertySections.Describe(spec, _kind).Title
            : "that setting";
        var message = r.Message.Trim();
        if (message.Length > 0 && !char.IsPunctuation(message[^1]))
        {
            message += ".";
        }
        var text = string.IsNullOrWhiteSpace(r.Hint) ? message : $"{message} {r.Hint}";
        App.Shell.ShowMessage(InfoBarSeverity.Warning, $"Couldn't change {label}", text, key: "rejected");
        App.Shell.Announce($"Couldn't change {label}. {text}");
    }

    // ------------------------------------------------------------------ building the page

    private DevicePanel CreatePanel(DevicePanelContext build) => _kind switch
    {
        DeviceKinds.Mouse => new MousePanel(build),
        DeviceKinds.Keyboard => new KeyboardPanel(build),
        DeviceKinds.Headset => new HeadsetPanel(build),
        DeviceKinds.LedStrip => new StripPanel(build),
        DeviceKinds.Gpu => new GpuPanel(build),
        _ => new GenericPanel(build),
    };

    /// <summary>Rebuild the sections when what the page shows changed (zones, properties, status, capabilities).</summary>
    private void Rebuild(bool force = false)
    {
        if (_device is null)
        {
            ShowNoDevice();
            return;
        }
        var d = _device.Summary;
        var signature = string.Join("|", d.Status, d.Hint, d.Model, App.Capabilities.HasProperties,
            string.Join(",", d.Zones.Select(z => $"{z.Name}:{z.LedCount}")),
            string.Join(",", App.Properties.GetSpecs(d.Id).Select(p => $"{p.Id}:{p.Access}:{p.Type}:{p.Options.Count}")));
        if (!force && signature == _signature)
        {
            UpdateHeader();
            return;
        }
        _signature = signature;

        TearDownPanel();
        Sections.Children.Clear();
        PageLayout.ClearSections();
        HeroCard.Visibility = Visibility.Visible;
        _build = new DevicePanelContext
        {
            Device = _device,
            Kind = _kind,
            Owner = this,
            Art = Art,
            Layout = PageLayout,
            Sections = Sections,
            Stage = KeyboardHost,
            HeroSide = HeroSide,
            Memory = _memory,
        };
        _panel = CreatePanel(_build);

        var catalog = App.Catalog.ResolveDevice(d.Id, d.Model, d.Kind);
        if (_panel.CatalogShape(catalog) is { } shape)
        {
            catalog = App.Catalog.WithShape(catalog, shape);
        }
        Art.Device = catalog;
        Art.ZoneNames = ZoneNames(catalog);
        AutomationProperties.SetName(Art, $"{NavigationModel.KindTitle(_kind)} picture");
        UpdateHeader();

        var plan = DeviceSectionPlanner.Plan(d, App.Capabilities.HasProperties,
            App.Properties.GetValues(d.Id), App.Properties.GetUnavailable(d.Id));
        if (plan.Mode != DevicePageMode.Controls)
        {
            Art.ShowCallouts = false;
            Sections.Children.Add(Spaced(DeviceNotice.Create(plan.EmptyOrStatusState!, plan.Mode, d.Status)));
        }
        else if (!_panel.TryBuild(plan))
        {
            // A keyboard whose keys aren't known (yet) is shown like any other device.
            _panel.Dispose();
            _panel = new GenericPanel(_build);
            _panel.TryBuild(plan);
        }

        ApplyDeviceChrome();
        UpdateHeader();
        UpdateCallouts();
        if (_preview is not null)
        {
            _preview.IsAnimated = EffectPreview.IsSourceAnimated(_device.Source);
            _preview.Invalidate();
        }
    }

    private static FrameworkElement Spaced(FrameworkElement e)
    {
        e.Margin = new Thickness(0, 16, 0, 0);
        return e;
    }

    private void ShowNoDevice()
    {
        Detach();
        _signature = null;
        HeroCard.Visibility = Visibility.Collapsed;
        HeaderPills.Visibility = Visibility.Collapsed;
        Sections.Children.Clear();
        PageLayout.ClearSections();
        PageLayout.Subtitle = null;
        var card = DeviceNotice.Create(
            new DeviceStatusPresentation("Not connected", $"No {NavigationModel.KindNoun(_kind)} is connected right now.", null, ShowHelpLink: true),
            DevicePageMode.CantControlYet, DeviceStatus.Offline);
        Sections.Children.Add(card);
    }

    /// <summary>The panel puts the status in the header and the name in the subtitle.</summary>
    private bool UsesHeaderChrome => _device is not null && _panel?.UsesHeaderChrome == true;

    /// <summary>Header and hero: name in the subtitle, status in the header, a hint under the mouse picture.</summary>
    private void ApplyDeviceChrome()
    {
        var header = UsesHeaderChrome;
        var stage = _panel?.DrawsStage == true; // drawn instead of the catalog picture
        DeviceName.Visibility = header ? Visibility.Collapsed : Visibility.Visible;
        Pills.Visibility = header ? Visibility.Collapsed : Visibility.Visible;
        HeaderPills.Visibility = header ? Visibility.Visible : Visibility.Collapsed;
        ArtHint.Visibility = _panel?.ShowsArtHint == true ? Visibility.Visible : Visibility.Collapsed;
        Art.Visibility = stage ? Visibility.Collapsed : Visibility.Visible;
        HeroRow.Visibility = stage ? Visibility.Collapsed : Visibility.Visible;
        KeyboardHost.Visibility = stage ? Visibility.Visible : Visibility.Collapsed;
        if (!stage)
        {
            KeyboardHost.Content = null;
        }
        Art.ArtHeight = _panel?.ArtHeight ?? 300;
        ApplyHeroLayout();
    }

    /// <summary>Picture and facts side by side on wide windows; the facts under the picture on narrow ones.</summary>
    private void ApplyHeroLayout()
    {
        var beside = _panel?.FactsBesidePicture == true;
        HeroSide.Visibility = beside ? Visibility.Visible : Visibility.Collapsed;
        if (!_heroLayoutHooked)
        {
            _heroLayoutHooked = true;
            HeroRow.SizeChanged += (_, _) => ApplyHeroLayout();
        }
        var wide = !beside || HeroRow.ActualWidth == 0 || HeroRow.ActualWidth >= 640;
        if (HeroRow.RowDefinitions.Count == 0)
        {
            HeroRow.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            HeroRow.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        }
        HeroRow.ColumnDefinitions[0].Width = beside && wide ? GridLength.Auto : new GridLength(1, GridUnitType.Star);
        HeroRow.ColumnDefinitions[1].Width = beside && wide ? new GridLength(1, GridUnitType.Star) : new GridLength(0);
        HeroRow.ColumnSpacing = beside && wide ? 36 : 0;
        HeroRow.RowSpacing = beside && !wide ? 16 : 0;
        Grid.SetColumn(HeroSide, wide ? 1 : 0);
        Grid.SetRow(HeroSide, wide ? 0 : 1);
        Art.Margin = beside && wide ? new Thickness(12, 0, 0, 0) : new Thickness(0);
    }

    private void UpdateHeader()
    {
        if (_device is null)
        {
            return;
        }
        var catalogName = Art.Device?.MatchedBy is CatalogMatchKind.Model or CatalogMatchKind.VidPid ? Art.Device.DisplayName : null;
        DeviceName.Text = catalogName ?? _device.Name;
        var vendor = _device.Vendor is { Length: > 0 } v && !DeviceName.Text.Contains(v, StringComparison.OrdinalIgnoreCase) ? v : null;
        PageLayout.Subtitle = UsesHeaderChrome
            ? string.Join(" · ", new[] { DeviceName.Text, vendor }.Where(s => !string.IsNullOrEmpty(s)))
            : DevicePicker.Visibility == Visibility.Visible ? null : vendor;
        UpdatePills();
    }

    /// <summary>Status, connection and battery in words under the picture (never colour only).</summary>
    private void UpdatePills()
    {
        if (_device is null)
        {
            return;
        }
        var pills = UsesHeaderChrome ? HeaderPills : Pills;
        Pills.Children.Clear();
        HeaderPills.Children.Clear();
        var id = _device.Id;
        var status = _device.Status;
        var connection = App.Properties.GetEntry(id, PropertyIds.ConnectionType);
        var statusText = DeviceNotice.StatusWords(status, _device.Kind, id);
        var statusKind = DeviceNotice.StatusKindFor(status);
        if (status == DeviceStatus.Ok && LinkIsDown(id))
        {
            statusText = DeviceWording.ReceiverOnlyWords(_device.Kind);
            statusKind = StatusKind.Neutral;
        }
        else if (status == DeviceStatus.Ok && connection is { HasValue: true })
        {
            statusText = $"Connected · {connection.DisplayValue}";
        }
        pills.Children.Add(new StatusPill { Text = statusText, Kind = statusKind });
        if (App.Properties.GetEntry(id, PropertyIds.BatteryLevel) is { Reading: { } reading } battery)
        {
            var charging = App.Properties.GetEntry(id, PropertyIds.BatteryCharging)?.BoolValue == true;
            pills.Children.Add(new StatusPill
            {
                Text = $"Battery {reading}{(charging ? ", charging" : "")}",
                Kind = battery.NumberValue is < 15 && !charging ? StatusKind.Warning : StatusKind.Neutral,
            });
        }
        if (_panel?.ShowsLightCount == true && _device.Zones.Sum(z => z.LedCount) is var lights and > 0)
        {
            pills.Children.Add(new StatusPill { Text = lights == 1 ? "1 light" : $"{lights} lights", Kind = StatusKind.Neutral, ShowDot = false });
        }
        if (_device.Zones.Count > 0 && !UsesHeaderChrome)
        {
            Pills.Children.Add(new StatusPill { Text = DevicePreview.Describe(_device.Source, App.Store.Effects), Kind = StatusKind.Accent, ShowDot = false });
        }
    }

    /// <summary>True when the receiver is there but says the device is off (<c>connection.link</c>).</summary>
    private static bool LinkIsDown(string id) =>
        App.Properties.GetEntry(id, PropertyIds.ConnectionLink)?.EnumValue == DeviceWording.LinkDown;

    /// <summary>The battery callout: the level and charging, the last level with its age, or why there is none.</summary>
    private string BatteryCallout(PropertyEntry level)
    {
        var id = level.DeviceId;
        var charging = App.Properties.GetEntry(id, PropertyIds.BatteryCharging)?.BoolValue == true;
        return level.Reading is { } reading ? reading + (charging ? ", charging" : "")
            : LinkIsDown(id) ? DeviceWording.OffWords(_kind)
            : "Not available right now";
    }

    /// <summary>Callout values: each callout's <c>binds</c> → the bound property's display value.</summary>
    private void UpdateCallouts()
    {
        if (_device is null || Art.Device is not { } catalog)
        {
            return;
        }
        var values = new Dictionary<string, string?>(StringComparer.Ordinal);
        var entries = App.Capabilities.HasProperties ? App.Properties.GetDeviceEntries(_device.Id) : null;
        foreach (var c in catalog.Callouts)
        {
            if (string.IsNullOrEmpty(c.Binds) || values.ContainsKey(c.Binds))
            {
                continue;
            }
            if (c.Binds.StartsWith("zone:", StringComparison.Ordinal))
            {
                var zone = c.Binds[5..];
                if (_device.Zones.Any(z => string.Equals(z.Name, zone, StringComparison.OrdinalIgnoreCase)))
                {
                    values[c.Binds] = DevicePreview.Describe(_device.Source, App.Store.Effects);
                }
                continue;
            }
            var entry = entries?.FirstOrDefault(e => e.Id == c.Binds)
                ?? entries?.FirstOrDefault(e => e.Id.StartsWith(c.Binds + ".", StringComparison.Ordinal));
            if (entry is not null)
            {
                // A mute switch answers "is it muted?": "Off" next to the microphone would read as "the mic is off".
                values[c.Binds] = entry.Id == PropertyIds.BatteryLevel ? BatteryCallout(entry)
                    : !entry.HasValue ? null
                    : entry.Id.EndsWith(".mute", StringComparison.Ordinal) && entry.BoolValue is { } muted ? (muted ? "Muted" : "On")
                    : entry.DisplayValue;
            }
        }
        _panel?.AddCalloutValues(values);
        Art.CalloutValues = values;
    }

    private Dictionary<string, string> ZoneNames(CatalogDevice catalog)
    {
        var names = new Dictionary<string, string>(StringComparer.Ordinal);
        if (_device is null)
        {
            return names;
        }
        foreach (var z in _device.Zones)
        {
            var name = App.Settings.GetUserZoneName(_device.Id, z.Name) ?? catalog.FriendlyZoneName(z.Name);
            if (name is not null)
            {
                names[z.Name] = name;
            }
        }
        return names;
    }

    private void RenderPreview(double t)
    {
        if (_device is null || _device.Zones.Count == 0)
        {
            return;
        }
        // A panel that draws the device itself hides the picture: render only what is shown.
        if (_panel?.DrawsStage != true)
        {
            _frame.Render(_device.Zones, _device.Source, _device.Brightness, t);
            if (ReferenceEquals(Art.ZoneColors, _frame.ByZone))
            {
                Art.RefreshPreview();
            }
            else
            {
                Art.ZoneColors = _frame.ByZone;
            }
        }
        _panel?.RenderPreview(t);
        var lights = 0;
        foreach (var z in _device.Zones)
        {
            lights += z.LedCount;
        }
        var text = _previewText.Get(lights, _device.Source, App.Store.Effects);
        if (Art.PreviewDescription != text)
        {
            Art.PreviewDescription = text;
        }
    }

    /// <summary>A label on the picture was invoked: move to the row it stands for (e.g. a button's mapping).</summary>
    private void OnArtItemInvoked(object? sender, DeviceArtItemEventArgs e)
    {
        Art.SelectedItemId = e.Id;
        if (e.Binds is not { } binds || _panel?.SelectFromPicture(binds) == true)
        {
            return;
        }
        if (binds.StartsWith("zone:", StringComparison.Ordinal))
        {
            NavigateToSection("lighting");
            return;
        }
        var row = FindRow(Sections, binds);
        if (row is null)
        {
            return;
        }
        row.StartBringIntoView(new BringIntoViewOptions { VerticalAlignmentRatio = 0.3, AnimationDesired = PreviewTimer.AnimationsEnabled });
        if (row.Content is Control c)
        {
            c.Focus(FocusState.Keyboard);
        }
        else if (FocusManager.FindFirstFocusableElement(row) is Control first)
        {
            first.Focus(FocusState.Keyboard);
        }
    }

    private static SettingsRow? FindRow(DependencyObject root, string binds)
    {
        var count = Microsoft.UI.Xaml.Media.VisualTreeHelper.GetChildrenCount(root);
        for (var i = 0; i < count; i++)
        {
            var child = Microsoft.UI.Xaml.Media.VisualTreeHelper.GetChild(root, i);
            if (child is SettingsRow { Tag: string id } row && (id == binds || id.StartsWith(binds + ".", StringComparison.Ordinal)))
            {
                return row;
            }
            if (FindRow(child, binds) is { } found)
            {
                return found;
            }
        }
        return null;
    }
}
