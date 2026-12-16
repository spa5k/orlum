// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Collections.Specialized;
using System.ComponentModel;
using Orlum.App.Controls;
using Orlum.App.Models;
using Orlum.App.Services;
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
/// nothing to control. Everything rebuilds live on <c>device.*</c>, descriptor and capability changes.
/// </summary>
[System.Diagnostics.CodeAnalysis.SuppressMessage("Design", "CA1001", Justification = "WinUI never disposes pages; this page releases its disposables in OnNavigatedFrom.")]
public sealed partial class DevicePage : ShellPage
{
    private readonly SectionBindings _bindings = new();
    private SectionBindings _sectionBindings = new();
    private LightingSection? _lighting;
    private PreviewTimer? _preview;
    private DeviceItem? _device;
    private string _kind = DeviceKinds.Other;
    private bool _pickerUpdating;
    private string? _signature;

    public DevicePage()
    {
        InitializeComponent();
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
        _bindings.Dispose();
    }

    public override void ApplyRequest(NavRequest request)
    {
        if (request.DeviceId is { } id && id != _device?.Id)
        {
            SelectDevice(id);
        }
        base.ApplyRequest(request);
    }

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
        _lighting?.Dispose();
        _lighting = null;
        _sectionBindings.Dispose();
        DisposeMouse();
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
                UpdateSidePanel();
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

    /// <summary>The lights panel names the scene that is on.</summary>
    private void OnStoreChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName == nameof(LightingStore.ActiveProfile))
        {
            UpdateSidePanel();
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

        _lighting?.Dispose();
        _lighting = null;
        _sectionBindings.Dispose();
        _sectionBindings = new SectionBindings();
        DisposeMouse();
        Sections.Children.Clear();
        PageLayout.ClearSections();
        HeroCard.Visibility = Visibility.Visible;

        var catalog = App.Catalog.ResolveDevice(d.Id, d.Model, d.Kind);
        if (IsMouse)
        {
            catalog = App.Catalog.WithShape(catalog, MouseShape());
        }
        else if (IsHeadset)
        {
            catalog = App.Catalog.WithShape(catalog, HeadsetShape);
        }
        else if (IsGpu)
        {
            catalog = App.Catalog.WithShape(catalog, GpuShape(catalog, d.Id));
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
        else if (IsMouse)
        {
            Art.ShowCallouts = true;
            BuildMouse(plan);
        }
        else if (KeyboardKeys() is { } keys)
        {
            BuildKeyboard(plan, keys);
        }
        else if (IsHeadset)
        {
            BuildHeadset(plan);
        }
        else if (IsStrip)
        {
            BuildStrip(plan);
        }
        else if (IsGpu)
        {
            BuildGpu(plan);
        }
        else
        {
            Art.ShowCallouts = true;
            foreach (var section in plan.Sections)
            {
                if (section.Kind == DeviceSectionKind.Lighting)
                {
                    _lighting = new LightingSection(_device, Art.ZoneNames);
                    Add(new BuiltSection("lighting", "Lighting", _lighting.Element));
                    continue;
                }
                foreach (var built in PropertySections.Build(section, d.Id, _kind, _sectionBindings))
                {
                    Add(built);
                }
            }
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

    private void Add(BuiltSection section)
    {
        Sections.Children.Add(section.Element);
        PageLayout.RegisterSection(section.Key, section.Title, section.Element);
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
        if (_stripView is not null && _device.Zones.Sum(z => z.LedCount) is var lights and > 0)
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
        if (IsMouse)
        {
            MouseCalloutValues(values);
        }
        Art.CalloutValues = values;
    }

    private IReadOnlyDictionary<string, string> ZoneNames(CatalogDevice catalog)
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
        Art.ZoneColors = DevicePreview.ZoneColors(_device.Zones, _device.Source, _device.Brightness, t);
        RenderKeyboardPreview(t);
        RenderStripPreview(t);
        var lights = _device.Zones.Sum(z => z.LedCount);
        var text = DevicePreview.PreviewText(lights, _device.Source, App.Store.Effects);
        if (Art.PreviewDescription != text)
        {
            Art.PreviewDescription = text;
        }
    }

    /// <summary>A label on the picture was invoked: move to the row it stands for (e.g. a button's mapping).</summary>
    private void OnArtItemInvoked(object? sender, DeviceArtItemEventArgs e)
    {
        Art.SelectedItemId = e.Id;
        if (e.Binds is not { } binds)
        {
            return;
        }
        if (IsMouse && !binds.StartsWith("zone:", StringComparison.Ordinal) && _partBody is not null)
        {
            SelectPart(binds); // the card is right under the picture: no scrolling away from it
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
