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
/// The page of one device, opened from Devices. The request's key is <c>device:&lt;kind&gt;</c> and names the device;
/// without one the first of the kind is shown. The page has the title ("Devices &gt; Aula F75"), the header with the
/// facts, and "About this device"; between them is one <see cref="IDevicePanel"/> per kind with the sections
/// <see cref="DeviceSectionPlanner"/> decides from real data, or the shared notice when there is nothing to control.
/// Everything rebuilds live on <c>device.*</c>, descriptor and capability changes.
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
    private string? _signature;
    private List<DeviceItem> _watched = [];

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
        PageLayout.Breadcrumbs = [Crumb.Devices];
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
            _signature = null;
        }
        Watch();
        Rebuild();
    }

    /// <summary>Follow every device the page shows (all memory sticks, else the one device).</summary>
    private void Watch()
    {
        var devices = PageDevices();
        if (devices.SequenceEqual(_watched))
        {
            return;
        }
        Unwatch();
        _watched = devices;
        foreach (var d in _watched)
        {
            d.PropertyChanged += OnDeviceChanged;
        }
    }

    private void Unwatch()
    {
        foreach (var d in _watched)
        {
            d.PropertyChanged -= OnDeviceChanged;
        }
        _watched = [];
    }

    private void Detach()
    {
        Unwatch();
        TearDownPanel();
    }

    /// <summary>True while any light the page draws moves.</summary>
    private bool AnyAnimated() => _watched.Any(d => d.Status == DeviceStatus.Ok && EffectPreview.IsSourceAnimated(d.Source));

    /// <summary>Dispose the shown panel and its build (bindings, lighting section).</summary>
    private void TearDownPanel()
    {
        _panel?.Dispose();
        _panel = null;
        _build?.Dispose();
        _build = null;
        Stage.Content = null;
    }

    /// <summary>The devices the page is for: the one shown, or all of its kind when they share a page.</summary>
    private List<DeviceItem> PageDevices() =>
        NavigationModel.GroupedKinds.Contains(_kind) ? DevicesOfKind() : _device is null ? [] : [_device];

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
                    _preview.IsAnimated = AnyAnimated();
                    _preview.Invalidate();
                }
                UpdateHeader();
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
            UpdateHeader();
        }
    }

    private void OnPropertyRejected(object? sender, PropertyRejection r)
    {
        if (r.DeviceId != _device?.Id || _panel?.ExplainRejection(r) == true)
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
        DeviceKinds.Headset or DeviceKinds.Microphone or DeviceKinds.Speaker => new HeadsetPanel(build),
        DeviceKinds.LedStrip or DeviceKinds.Light => new StripPanel(build),
        DeviceKinds.Gpu => new GpuPanel(build),
        DeviceKinds.Motherboard or DeviceKinds.Cooler or DeviceKinds.FanHub => new MotherboardPanel(build),
        DeviceKinds.Dram => new MemoryPanel(build),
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
            string.Join(",", App.Properties.GetSpecs(d.Id).Select(p => $"{p.Id}:{p.Access}:{p.Type}:{p.Options.Count}")),
            string.Join(",", PageDevices().Select(x => $"{x.Id}:{x.Status}:{x.Summary.Experimental}")));
        if (!force && signature == _signature)
        {
            UpdateHeader();
            return;
        }
        _signature = signature;

        TearDownPanel();
        Sections.Children.Clear();
        PageLayout.ClearSections();
        About.Children.Clear();
        Notice.Children.Clear();
        if (PageDevices().Any(x => x.Summary.Experimental))
        {
            Notice.Children.Add(BuildExperimentalNotice());
        }
        _build = new DevicePanelContext
        {
            Device = _device,
            Devices = PageDevices(),
            Kind = _kind,
            Owner = this,
            Art = Art,
            Header = Header,
            Layout = PageLayout,
            Sections = Sections,
            Stage = Stage,
            Memory = _memory,
        };
        _panel = CreatePanel(_build);

        var catalog = App.Catalog.ResolveDevice(d.Id, d.Model, d.Kind);
        if (_panel.CatalogShape(catalog) is { } shape)
        {
            catalog = App.Catalog.WithShape(catalog, shape);
        }
        Art.Device = catalog;
        Header.Art.Device = catalog;
        Art.ZoneNames = ZoneNames(catalog);
        AutomationProperties.SetName(Art, $"{NavigationModel.KindTitle(_kind)} picture");
        UpdateHeader();

        var plan = DeviceSectionPlanner.Plan(d, App.Capabilities.HasProperties,
            App.Properties.GetValues(d.Id), App.Properties.GetUnavailable(d.Id));
        if (plan.Mode != DevicePageMode.Controls)
        {
            Sections.Children.Add(Spaced(DeviceNotice.Create(plan.EmptyOrStatusState!, plan.Mode, d.Status)));
        }
        else if (!_panel.TryBuild(plan))
        {
            // A keyboard whose keys aren't known (yet) is shown like any other device.
            _panel.Dispose();
            _panel = new GenericPanel(_build);
            _panel.TryBuild(plan);
        }

        ApplyLayout(controls: plan.Mode == DevicePageMode.Controls);
        // Strips and memory show their number of lights on the page already.
        About.Children.Add(BuildAbout(PageDevices() is { Count: > 1 } several ? several : [_device], lights: _panel is not (StripPanel or MemoryPanel)));
        UpdateHeader();
        UpdateCallouts();
        if (_preview is not null)
        {
            _preview.IsAnimated = AnyAnimated();
            _preview.Invalidate();
        }
    }

    /// <summary>Says that the driver is untested and asks how it went; the only way it becomes a tested one.</summary>
    private static SettingsRow BuildExperimentalNotice()
    {
        var tell = new HyperlinkButton { Content = "Tell us how it works", NavigateUri = new Uri(SupportCliLocator.DriverReportUrl) };
        AutomationProperties.SetName(tell, "Tell us how it works, on GitHub");
        return new SettingsRow
        {
            Header = DeviceListWording.ExperimentalLabel,
            Description = DeviceListWording.ExperimentalText,
            Glyph = Glyphs.Info,
            Content = tell,
            Margin = new Thickness(0, 0, 0, 16),
        };
    }

    private static FrameworkElement Spaced(FrameworkElement e)
    {
        e.Margin = new Thickness(0, 4, 0, 0);
        return e;
    }

    private void ShowNoDevice()
    {
        Detach();
        _signature = null;
        PageLayout.Title = NavigationModel.KindTitle(_kind);
        Header.Visibility = Visibility.Collapsed;
        PictureCard.Visibility = Visibility.Collapsed;
        Stage.Visibility = Visibility.Collapsed;
        Sections.Children.Clear();
        About.Children.Clear();
        Notice.Children.Clear();
        PageLayout.ClearSections();
        var card = DeviceNotice.Create(
            new DeviceStatusPresentation("Not connected", $"No {NavigationModel.KindNoun(_kind)} is connected right now.", null, ShowHelpLink: true),
            DevicePageMode.CantControlYet, DeviceStatus.Offline);
        Sections.Children.Add(card);
    }

    /// <summary>What is above the sections: the header, the large picture or what the panel draws.</summary>
    private void ApplyLayout(bool controls)
    {
        var picture = controls && _panel?.ShowsPicture == true;
        Header.Visibility = Visibility.Visible;
        Header.Art.Visibility = !controls || _panel?.ShowsHeaderPicture != false ? Visibility.Visible : Visibility.Collapsed;
        Header.ShowBattery = !controls || _panel?.ShowsHeaderBattery != false;
        PictureCard.Visibility = picture ? Visibility.Visible : Visibility.Collapsed;
        Art.ShowCallouts = picture;
        Art.ArtHeight = _panel?.PictureHeight ?? 260;
        Stage.Visibility = Stage.Content is null ? Visibility.Collapsed : Visibility.Visible;
    }

    private string DeviceTitle(DeviceItem device) =>
        NavigationModel.GroupedKinds.Contains(_kind) ? NavigationModel.KindTitle(_kind) : device.Name;

    private void UpdateHeader()
    {
        if (_device is null)
        {
            return;
        }
        var title = DeviceTitle(_device);
        PageLayout.Title = title;
        Header.Title = _kind == DeviceKinds.Other ? "Device" : NavigationModel.KindTitle(_kind);
        Header.Caption = _device.Vendor is { Length: > 0 } v && !title.Contains(v, StringComparison.OrdinalIgnoreCase) ? v : null;
        Header.Update(_device);
        if (_device.Status != DeviceStatus.Ok)
        {
            // The card under the header says what is wrong; the header doesn't say it again.
            Header.SetFact("status", "", "", null);
        }
        _panel?.UpdateHeader(Header);
    }

    /// <summary>
    /// "About this device": who made it, its model and firmware, and the id to quote when asking for help. Several
    /// devices on one page (memory sticks) say each fact once, and per stick only where they differ.
    /// </summary>
    private static SettingsExpanderRow BuildAbout(IReadOnlyList<DeviceItem> devices, bool lights)
    {
        var several = devices.Count > 1;
        var about = new SettingsExpanderRow
        {
            Header = several ? "About these devices" : "About this device",
            Description = "Model, version and the details to give when asking for help",
            Glyph = Glyphs.Info,
            Margin = new Thickness(0, 28, 0, 0),
        };
        var facts = devices.Select(device =>
        {
            var s = device.Summary;
            IReadOnlyList<(string, string?)> list =
            [
                ("Name", s.Name),
                ("Maker", s.Vendor),
                ("Model", s.Model),
                ("Firmware", s.FirmwareVersion),
                ("Lights", lights && device.Zones.Sum(z => z.LedCount) is > 0 and var n ? $"{n}" : null),
                ("Device id", device.Id),
            ];
            return list;
        }).ToList();
        var rows = new List<object>();
        foreach (var (title, value) in LightGroupWords.Merge(facts))
        {
            var text = UiFactory.Caption(value);
            text.IsTextSelectionEnabled = true;
            text.TextWrapping = TextWrapping.Wrap;
            rows.Add(new SettingsRow { Header = title, Content = text });
        }
        about.Items = rows;
        return about;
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
        // One of the two pictures is shown, or neither when the panel draws the device itself.
        var art = PictureCard.Visibility == Visibility.Visible ? Art : Header.Art.Visibility == Visibility.Visible ? Header.Art : null;
        if (art is not null)
        {
            // A device that isn't working is drawn unlit: its lights don't show what was asked of them.
            _frame.Render(_device.Zones, _device.Status == DeviceStatus.Ok ? _device.Source : null, _device.Brightness, t);
            if (ReferenceEquals(art.ZoneColors, _frame.ByZone))
            {
                art.RefreshPreview();
            }
            else
            {
                art.ZoneColors = _frame.ByZone;
            }
        }
        _panel?.RenderPreview(t);
        if (art != Art)
        {
            return;
        }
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
        // A connector stands for its zone.
        var binds = e.Binds ?? (e.Zone is { } zone ? "zone:" + zone : null);
        if (binds is null || _panel?.SelectFromPicture(binds) == true)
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
