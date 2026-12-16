// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Controls;
using Orlum.App.Models;
using Orlum.App.Services;
using Orlum.App.Views.Sections;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Orlum.App.Views.DevicePanels;

/// <summary>
/// The part of the device page that differs per device kind (mouse, keyboard, headset, graphics card, light strip and
/// the generic layout). The page keeps the header, the picture, the device picker and the live updates; a panel builds
/// the sections for one device and one plan, and answers what the page asks it while it is shown. A panel is built
/// once and disposed when the page rebuilds.
/// </summary>
internal interface IDevicePanel : IDisposable
{
    /// <summary>The status goes in the header and the name in the subtitle (instead of under the picture).</summary>
    bool UsesHeaderChrome { get; }

    /// <summary>The panel draws the device itself (keys, lights) in place of the catalog picture.</summary>
    bool DrawsStage { get; }

    /// <summary>The panel shows facts beside the picture (<see cref="DevicePanelContext.HeroSide"/>).</summary>
    bool FactsBesidePicture { get; }

    /// <summary>Height of the catalog picture.</summary>
    double ArtHeight { get; }

    /// <summary>The header shows how many lights the device has.</summary>
    bool ShowsLightCount { get; }

    /// <summary>"Choose a part of the mouse" under the picture.</summary>
    bool ShowsArtHint { get; }

    /// <summary>The catalog shape to draw for this device, or null to keep what the catalog resolved.</summary>
    string? CatalogShape(CatalogDevice catalog);

    /// <summary>Build the sections; false when this layout can't show the device (the page then uses the generic one).</summary>
    bool TryBuild(DevicePagePlan plan);

    /// <summary>The device's look (source, brightness) or the active scene changed.</summary>
    void UpdateLook();

    /// <summary>Draw one preview frame of what the panel draws itself (see <see cref="DrawsStage"/>).</summary>
    void RenderPreview(double timeSeconds);

    /// <summary>Add or change callout values (the catalog callouts' <c>binds</c> → text).</summary>
    void AddCalloutValues(Dictionary<string, string?> values);

    /// <summary>A label on the picture was invoked; true when the panel handled it.</summary>
    bool SelectFromPicture(string binds);

    /// <summary>Show a section the panel hides (a tab); true when handled.</summary>
    bool NavigateToSection(string section);
}

/// <summary>What a panel builds into, for one device and one page build. Disposed with the build.</summary>
internal sealed class DevicePanelContext : IDisposable
{
    public required DeviceItem Device { get; init; }

    public required string Kind { get; init; }

    /// <summary>The page (theme resources, dispatcher, XAML root).</summary>
    public required FrameworkElement Owner { get; init; }

    public required DeviceArt Art { get; init; }

    public required PageScaffold Layout { get; init; }

    /// <summary>Where the sections go, under the picture.</summary>
    public required StackPanel Sections { get; init; }

    /// <summary>In place of the picture, for panels that draw the device (<see cref="IDevicePanel.DrawsStage"/>).</summary>
    public required ContentControl Stage { get; init; }

    /// <summary>Beside the picture (<see cref="IDevicePanel.FactsBesidePicture"/>).</summary>
    public required ContentControl HeroSide { get; init; }

    /// <summary>What the panels remember while the page is open (the chosen part, tab, chart, keys).</summary>
    public required DevicePanelMemory Memory { get; init; }

    /// <summary>Property bindings of this build.</summary>
    public SectionBindings Bindings { get; } = new();

    /// <summary>The lighting section of this build, if one was made.</summary>
    public LightingSection? Lighting { get; private set; }

    /// <summary>Make this build's lighting section.</summary>
    public LightingSection CreateLighting()
    {
        Lighting?.Dispose();
        Lighting = new LightingSection(Device, Art.ZoneNames);
        return Lighting;
    }

    /// <summary>Register a section for search and "go to" without adding it anywhere.</summary>
    public void Register(string key, string title, FrameworkElement element) => Layout.RegisterSection(key, title, element);

    /// <summary>Add a built section to <paramref name="panel"/> and register it.</summary>
    public void AddTo(Panel panel, BuiltSection section)
    {
        panel.Children.Add(section.Element);
        Layout.RegisterSection(section.Key, section.Title, section.Element);
    }

    public void Dispose()
    {
        Lighting?.Dispose();
        Lighting = null;
        Bindings.Dispose();
    }
}

/// <summary>What the device panels remember across rebuilds while the page is open.</summary>
internal sealed class DevicePanelMemory
{
    public DevicePanelMemory(KeyboardKeyNames keyNames)
    {
        KeyNames = keyNames;
    }

    /// <summary>The mouse part shown under the picture.</summary>
    public string? MousePart { get; set; }

    /// <summary>The headset tab shown.</summary>
    public string HeadsetTab { get; set; } = HeadsetPanel.TabSound;

    /// <summary>The graphics card reading in the chart.</summary>
    public string? GpuChartId { get; set; }

    /// <summary>Keyboards' light names by key.</summary>
    public KeyboardKeyNames KeyNames { get; }

    /// <summary>Paint keys (true) or effect (false), per device.</summary>
    public (string DeviceId, bool Paint)? KeyMode { get; set; }

    /// <summary>The chosen keys, per device.</summary>
    public (string DeviceId, string[] Keys)? KeySelection { get; set; }
}

/// <summary>Defaults for <see cref="IDevicePanel"/>: nothing beside the picture, no header chrome.</summary>
internal abstract class DevicePanel : IDevicePanel
{
    protected DevicePanel(DevicePanelContext context)
    {
        Context = context;
    }

    protected DevicePanelContext Context { get; }

    protected DeviceItem Device => Context.Device;

    protected string Kind => Context.Kind;

    protected DeviceArt Art => Context.Art;

    /// <summary>True once <see cref="TryBuild"/> succeeded.</summary>
    protected bool Built { get; private set; }

    public virtual bool UsesHeaderChrome => Built;

    public virtual bool DrawsStage => false;

    public virtual bool FactsBesidePicture => false;

    public virtual double ArtHeight => 300;

    public virtual bool ShowsLightCount => false;

    public virtual bool ShowsArtHint => false;

    public virtual string? CatalogShape(CatalogDevice catalog) => null;

    public bool TryBuild(DevicePagePlan plan)
    {
        Built = Build(plan);
        return Built;
    }

    protected abstract bool Build(DevicePagePlan plan);

    public virtual void UpdateLook()
    {
    }

    public virtual void RenderPreview(double timeSeconds)
    {
    }

    public virtual void AddCalloutValues(Dictionary<string, string?> values)
    {
    }

    public virtual bool SelectFromPicture(string binds) => false;

    public virtual bool NavigateToSection(string section) => false;

    public void Dispose()
    {
        Dispose(true);
        GC.SuppressFinalize(this);
    }

    protected virtual void Dispose(bool disposing)
    {
    }

    /// <summary>Settings rows for <paramref name="entries"/> in one group named <paramref name="name"/>.</summary>
    protected FrameworkElement Rows(string name, List<PropertyEntry> entries)
    {
        var group = new SettingsGroup();
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(group, name);
        foreach (var e in entries)
        {
            group.Items.Add(PropertySections.Row(e, Kind, Context.Bindings));
        }
        return group;
    }
}

/// <summary>Every other kind: the picture with its callouts, then one section per data group.</summary>
internal sealed class GenericPanel : DevicePanel
{
    public GenericPanel(DevicePanelContext context)
        : base(context)
    {
    }

    public override bool UsesHeaderChrome => false;

    protected override bool Build(DevicePagePlan plan)
    {
        Art.ShowCallouts = true;
        foreach (var section in plan.Sections)
        {
            if (section.Kind == DeviceSectionKind.Lighting)
            {
                Context.AddTo(Context.Sections, new BuiltSection("lighting", "Lighting", Context.CreateLighting().Element));
                continue;
            }
            foreach (var built in PropertySections.Build(section, Device.Id, Kind, Context.Bindings))
            {
                Context.AddTo(Context.Sections, built);
            }
        }
        return true;
    }
}
