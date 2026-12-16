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
/// The part of the device page that differs per device kind: what is worth showing first (the keys, the buttons, the
/// readings, the headers) and the settings that kind has. The page keeps the title, the header with its picture and
/// facts, the live updates and "About this device"; a panel builds the rest for one device and one plan, and answers
/// what the page asks it while it is shown. A panel is built once and disposed when the page rebuilds.
/// </summary>
internal interface IDevicePanel : IDisposable
{
    /// <summary>Show the device's large picture with its labels above the sections (the header then has no picture).</summary>
    bool ShowsPicture { get; }

    /// <summary>Height of the large picture.</summary>
    double PictureHeight { get; }

    /// <summary>Show the small picture in the header; false when the panel draws the device itself.</summary>
    bool ShowsHeaderPicture { get; }

    /// <summary>Show the battery in the header; false when the panel leads with the battery itself.</summary>
    bool ShowsHeaderBattery { get; }

    /// <summary>The catalog shape to draw for this device, or null to keep what the catalog resolved.</summary>
    string? CatalogShape(CatalogDevice catalog);

    /// <summary>Build the sections; false when this layout can't show the device (the page then uses the generic one).</summary>
    bool TryBuild(DevicePagePlan plan);

    /// <summary>The device's look (source, brightness) or the active profile changed.</summary>
    void UpdateLook();

    /// <summary>Draw one preview frame of what the panel draws itself (<see cref="DevicePanelContext.Stage"/>).</summary>
    void RenderPreview(double timeSeconds);

    /// <summary>Add or change callout values (the catalog callouts' <c>binds</c> → text).</summary>
    void AddCalloutValues(Dictionary<string, string?> values);

    /// <summary>A label on the picture was invoked; true when the panel handled it.</summary>
    bool SelectFromPicture(string binds);

    /// <summary>Show a section the panel hides (a tab); true when handled.</summary>
    bool NavigateToSection(string section);

    /// <summary>A change was refused and has gone back; true when the panel said why itself (no page message then).</summary>
    bool ExplainRejection(PropertyRejection rejection);

    /// <summary>Change the header's facts after the page set them from the shown device (several devices on one page).</summary>
    void UpdateHeader(DeviceHeader header);
}

/// <summary>What a panel builds into, for one device and one page build. Disposed with the build.</summary>
internal sealed class DevicePanelContext : IDisposable
{
    public required DeviceItem Device { get; init; }

    /// <summary>
    /// Every device this page is for: just <see cref="Device"/>, or all of them for kinds that share one page
    /// (<see cref="NavigationModel.GroupedKinds"/>: memory sticks).
    /// </summary>
    public required IReadOnlyList<DeviceItem> Devices { get; init; }

    public required string Kind { get; init; }

    /// <summary>The page (theme resources, dispatcher, XAML root).</summary>
    public required FrameworkElement Owner { get; init; }

    /// <summary>The large picture (<see cref="IDevicePanel.ShowsPicture"/>); the page feeds it the labels and the lights.</summary>
    public required DeviceArt Art { get; init; }

    /// <summary>The top of the page: add a fact here only when nothing below shows it.</summary>
    public required DeviceHeader Header { get; init; }

    public required PageScaffold Layout { get; init; }

    /// <summary>Where the sections go: cards in one column.</summary>
    public required StackPanel Sections { get; init; }

    /// <summary>Above the sections: what the panel draws itself (keys, lights, readings). Nothing by default.</summary>
    public required ContentControl Stage { get; init; }

    /// <summary>What the panels remember while the page is open (the chosen part, tab, chart, keys).</summary>
    public required DevicePanelMemory Memory { get; init; }

    /// <summary>Property bindings of this build.</summary>
    public SectionBindings Bindings { get; } = new();

    /// <summary>The lighting settings of this build, if made.</summary>
    public LightingEditor? Lighting { get; private set; }

    /// <summary>Make this build's lighting settings, for every device of the page.</summary>
    public LightingEditor CreateLighting(LightingChoice? custom = null, Func<float, CancellationToken, Task>? setBrightness = null, Func<bool, Task>? setOn = null, bool hideZoneChoice = false)
    {
        Lighting?.Dispose();
        Lighting = new LightingEditor(Devices, string.Join(",", Devices.Select(d => d.Id)), new LightingEditorOptions
        {
            Noun = NavigationModel.KindNoun(Kind),
            ZoneNames = Art.ZoneNames,
            Custom = custom,
            SetBrightness = setBrightness,
            SetOn = setOn,
            HideZoneChoice = hideZoneChoice,
        });
        return Lighting;
    }

    /// <summary>Add the standard Lighting section (registered as <c>lighting</c>).</summary>
    public LightingEditor AddLighting(LightingChoice? custom = null, Func<float, CancellationToken, Task>? setBrightness = null)
    {
        var editor = CreateLighting(custom, setBrightness);
        AddTo(Sections, new BuiltSection("lighting", "Lighting", editor.Section()));
        return editor;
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

    /// <summary>Keyboards' light names by key.</summary>
    public KeyboardKeyNames KeyNames { get; }

    /// <summary>The chosen keys, per device.</summary>
    public (string DeviceId, string[] Keys)? KeySelection { get; set; }

    /// <summary>The memory stick changed on its own, or null for all sticks together.</summary>
    public string? MemoryStick { get; set; }
}

/// <summary>Defaults for <see cref="IDevicePanel"/>: the small picture in the header, then the sections.</summary>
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

    public virtual bool ShowsPicture => false;

    public virtual double PictureHeight => 260;

    public virtual bool ShowsHeaderPicture => !ShowsPicture;

    public virtual bool ShowsHeaderBattery => true;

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

    public virtual bool ExplainRejection(PropertyRejection rejection) => false;

    public virtual void UpdateHeader(DeviceHeader header)
    {
    }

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

/// <summary>Every other kind: its settings, one section per group of data, with the lights first.</summary>
internal sealed class GenericPanel : DevicePanel
{
    public GenericPanel(DevicePanelContext context)
        : base(context)
    {
    }

    protected override bool Build(DevicePagePlan plan)
    {
        if (plan.Sections.Any(s => s.Kind == DeviceSectionKind.Lighting))
        {
            Context.AddLighting();
        }
        foreach (var section in plan.Sections.Where(s => s.Kind is not (DeviceSectionKind.Lighting or DeviceSectionKind.Battery)))
        {
            foreach (var built in PropertySections.Build(section, Device.Id, Kind, Context.Bindings))
            {
                Context.AddTo(Context.Sections, built);
            }
        }
        return true;
    }
}
