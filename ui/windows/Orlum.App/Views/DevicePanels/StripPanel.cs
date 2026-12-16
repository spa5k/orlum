// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Controls;
using Orlum.App.Services;
using Orlum.App.Views.Sections;
using Orlum.Client;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace Orlum.App.Views.DevicePanels;

/// <summary>
/// Light strips and other lights: the strip itself first, drawn large with its live colours and movement (one strip per
/// part when it has several), its number of lights as a quiet fact with "Wrong number of lights?" where the count can
/// be set, then the shared lighting settings and whatever else the device has. Lights too few to draw as a strip keep
/// the small picture in the header instead.
/// </summary>
internal sealed class StripPanel : DevicePanel
{
    /// <summary>Fewer lights than this are not drawn as a strip.</summary>
    private const int MinStripLights = 3;

    private readonly PreviewFrame _frame = new();
    private readonly List<(StripView View, ZoneSummary Zone)> _strips = [];
    private string? _describedFor;

    public StripPanel(DevicePanelContext context)
        : base(context)
    {
    }

    public override bool ShowsHeaderPicture => _strips.Count == 0;

    protected override bool Build(DevicePagePlan plan)
    {
        Art.ShowCallouts = false;
        var device = Device;
        var lights = device.Zones.Sum(z => Math.Max(0, z.LedCount));
        if (lights >= MinStripLights && device.Zones.Any(z => z.Shape != "single"))
        {
            Context.Stage.Content = BuildStage(device, lights);
        }
        if (plan.Sections.Any(s => s.Kind == DeviceSectionKind.Lighting))
        {
            Context.AddLighting();
        }
        foreach (var section in plan.Sections.Where(s => s.Kind is not (DeviceSectionKind.Lighting or DeviceSectionKind.Battery)))
        {
            foreach (var built in PropertySections.Build(section, device.Id, Kind, Context.Bindings))
            {
                Context.AddTo(Context.Sections, built);
            }
        }
        UpdateLook();
        return true;
    }

    private string ZoneTitle(string zone) => Art.ZoneNames?.GetValueOrDefault(zone) ?? zone;

    /// <summary>The strip (or one per part) in a card, with the number of lights under it.</summary>
    private Card BuildStage(DeviceItem device, int lights)
    {
        var parts = device.Zones.Where(z => z.LedCount > 0).ToList();
        var panel = new StackPanel { Spacing = 4 };
        foreach (var zone in parts)
        {
            if (parts.Count > 1)
            {
                var name = UiFactory.Caption($"{ZoneTitle(zone.Name)} · {LightGroupWords.Lights(zone.LedCount)}");
                name.Margin = new Thickness(Strip.Inset, _strips.Count == 0 ? 0 : 10, 0, 0);
                AutomationProperties.SetAccessibilityView(name, Microsoft.UI.Xaml.Automation.Peers.AccessibilityView.Raw);
                panel.Children.Add(name);
            }
            var view = new StripView();
            _strips.Add((view, zone));
            panel.Children.Add(view);
        }

        var footer = new Grid { Margin = new Thickness(Strip.Inset, 0, 0, 0), ColumnSpacing = 12 };
        footer.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        footer.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var count = UiFactory.Caption(parts.Count > 1 ? $"{LightGroupWords.Lights(lights)} in {parts.Count} parts" : LightGroupWords.Lights(lights));
        count.VerticalAlignment = VerticalAlignment.Center;
        footer.Children.Add(count);
        if (LightCountHelp.Applies(device))
        {
            var link = LightCountHelp.Link(device, ZoneTitle);
            Grid.SetColumn(link, 1);
            footer.Children.Add(link);
        }
        panel.Children.Add(footer);

        var card = new Card { Content = panel, Padding = new Thickness(16, 18, 16, 10) };
        AutomationProperties.SetName(card, NavigationModel.KindTitle(Kind));
        Context.Register("strip", NavigationModel.KindTitle(Kind), card);
        return card;
    }

    public override void UpdateLook()
    {
        // The pictures' words change with the look only, not with every frame.
        var key = DevicePreview.Describe(Device.Source, App.Store.Effects);
        if (key == _describedFor)
        {
            return;
        }
        _describedFor = key;
        foreach (var (view, zone) in _strips)
        {
            view.Description = DevicePreview.PreviewText(zone.LedCount, Device.Source, App.Store.Effects);
        }
    }

    public override void RenderPreview(double timeSeconds)
    {
        if (_strips.Count == 0)
        {
            return;
        }
        // Dim lights stay visible: the strip shows the colours, the Brightness setting says how bright they are.
        var lit = Device.Source is not OffSource;
        var shown = lit ? 0.45f + 0.55f * Math.Clamp(Device.Brightness, 0f, 1f) : 0f;
        _frame.Render(Device.Zones, Device.Source, shown, timeSeconds);
        foreach (var (view, zone) in _strips)
        {
            if (_frame.ByZone.TryGetValue(zone.Name, out var colours))
            {
                view.SetColors(colours);
            }
        }
    }

    /// <summary>Layout numbers shared with the strip picture.</summary>
    private static class Strip
    {
        /// <summary>Where the strip's first light sits, so the words under it line up.</summary>
        public const double Inset = 14;
    }
}
