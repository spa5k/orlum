// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Controls;
using Orlum.App.Models;
using Orlum.App.Services;
using Orlum.App.Views.Sections;
using Orlum.Client;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Windows.ApplicationModel.DataTransfer;
using Windows.System;

namespace Orlum.App.Views.DevicePanels;

/// <summary>
/// A motherboard, cooler or fan controller. People change the lights of everything plugged into it and want to know
/// which connector is which, so the page leads with the board and its light connectors marked (pointing at a
/// connector's row marks it on the picture), then "All lights" (the shared lighting editor), then one expander per
/// connector: its name, light count and live colours, and inside its own switch and colour (only while the board shows
/// colours: the service plays effects on whole devices only), a new name, and lighting it up alone to find it. Light
/// counts stay read-only: "Wrong number of lights?" gives the command to copy. Cooling readings follow when the board
/// reports them.
/// </summary>
internal sealed class MotherboardPanel : DevicePanel
{
    private const double FindSeconds = 3;

    /// <summary>Colours of connectors switched off here, so switching on brings them back (this app session).</summary>
    private static readonly Dictionary<string, string> OffColours = new(StringComparer.Ordinal);

    private readonly List<Connector> _connectors = [];
    private readonly PreviewFrame _frame = new();
    private LatestWinsThrottle<Func<CancellationToken, Task>>? _throttle;
    private CatalogDevice? _catalog;
    private bool _picture;
    private bool _updating;
    private bool _finding;

    public MotherboardPanel(DevicePanelContext context)
        : base(context)
    {
    }

    /// <summary>One connector's expander and the controls that follow the board's look.</summary>
    private sealed class Connector
    {
        public required ZoneSummary Zone { get; init; }

        public required SettingsExpanderRow Row { get; init; }

        public required StripView Strip { get; init; }

        /// <summary>The catalog's connector on the picture, if the board is known.</summary>
        public CatalogConnector? OnPicture { get; init; }

        public ToggleSwitch? Switch { get; set; }

        public ColourSwatches? Colours { get; set; }

        public Button? Find { get; set; }

        /// <summary>Whether the rows inside are the ones for a board showing colours.</summary>
        public bool? Alone { get; set; }
    }

    public override bool ShowsPicture => _picture;

    public override double PictureHeight => 240;

    // ------------------------------------------------------------------ layout

    protected override bool Build(DevicePagePlan plan)
    {
        var device = Device;
        _catalog = Art.Device;
        _throttle = UiThrottle.ReportLightsErrors(Context.Owner.DispatcherQueue);
        var zones = device.Zones;
        var hasLights = zones.Count > 0 && plan.Sections.Any(s => s.Kind == DeviceSectionKind.Lighting);

        if (hasLights)
        {
            // The picture only when it can mark the board's own connectors.
            _picture = zones.Count > 1 && zones.Any(z => PictureConnector(z.Name) is not null);
            if (_picture)
            {
                Art.ConnectorValues = zones.ToDictionary(z => z.Name, _ => (string?)null, StringComparer.Ordinal);
            }

            var editor = Context.CreateLighting(hideZoneChoice: zones.Count > 1);
            AutomationProperties.SetName(editor.Group, "All lights");
            var all = new StackPanel();
            all.Children.Add(new SectionHeader { Title = "All lights" });
            all.Children.Add(editor.Group);
            Context.AddTo(Context.Sections, new BuiltSection("lighting", "All lights", all));

            if (zones.Count > 1)
            {
                Context.AddTo(Context.Sections, new BuiltSection("connectors", "Connectors", BuildConnectors(device)));
            }
            else
            {
                editor.Group.Items.Add(WrongCountRow());
            }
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

    private CatalogConnector? PictureConnector(string zone) =>
        _catalog?.Connectors.FirstOrDefault(c => string.Equals(c.Zone, zone, StringComparison.OrdinalIgnoreCase));

    private string CatalogName(string zone) => _catalog?.FriendlyZoneName(zone) ?? PictureConnector(zone)?.Label ?? zone;

    private string ConnectorName(string zone) => App.Settings.GetUserZoneName(Device.Id, zone) ?? CatalogName(zone);

    private StackPanel BuildConnectors(DeviceItem device)
    {
        var group = new SettingsGroup();
        AutomationProperties.SetName(group, "Connectors");
        // In the board's printed order (JAF, JARGB 1, 2, 3), as people find them on the board.
        foreach (var zone in device.Zones.OrderBy(z => PictureConnector(z.Name)?.Label ?? z.Name, StringComparer.OrdinalIgnoreCase))
        {
            group.Items.Add(BuildConnector(zone));
        }
        group.Items.Add(WrongCountRow());

        var panel = new StackPanel();
        panel.Children.Add(new SectionHeader { Title = "Connectors" });
        panel.Children.Add(group);
        return panel;
    }

    private SettingsExpanderRow BuildConnector(ZoneSummary zone)
    {
        var strip = new StripView(compact: true) { Width = 180, VerticalAlignment = VerticalAlignment.Center };
        var onPicture = PictureConnector(zone.Name);
        var name = ConnectorName(zone.Name);
        var row = new SettingsExpanderRow
        {
            Header = name,
            Description = BoardConnectors.Description(onPicture?.Label, name, zone.LedCount),
            Glyph = Glyphs.Lighting,
            Content = strip,
        };
        var connector = new Connector { Zone = zone, Row = row, Strip = strip, OnPicture = onPicture };
        _connectors.Add(connector);

        if (onPicture is not null)
        {
            // Pointing at the row (or moving to it with the keyboard) marks its connector on the picture.
            row.PointerEntered += (_, _) => Art.SelectedItemId = onPicture.Id;
            row.PointerExited += (_, _) =>
            {
                if (Art.SelectedItemId == onPicture.Id)
                {
                    Art.SelectedItemId = null;
                }
            };
            row.GotFocus += (_, _) => Art.SelectedItemId = onPicture.Id;
        }
        return row;
    }

    /// <summary>The rows inside a connector: its own switch and colour (or why not), its name, finding it.</summary>
    private void FillConnector(Connector c)
    {
        var alone = BoardConnectors.CanSetAlone(Device.Source);
        if (c.Alone == alone)
        {
            return;
        }
        c.Alone = alone;
        var zone = c.Zone.Name;
        var rows = new List<object>();
        c.Switch = null;
        c.Colours = null;
        if (alone)
        {
            var toggle = new ToggleSwitch { OnContent = "On", OffContent = "Off", MinWidth = 0 };
            AutomationProperties.SetName(toggle, $"{ConnectorName(zone)} lights");
            toggle.Toggled += (_, _) =>
            {
                if (!_updating)
                {
                    SetConnectorOn(c, toggle.IsOn);
                }
            };
            c.Switch = toggle;
            rows.Add(new SettingsRow { Header = "Lights", Description = "Only this connector", Content = toggle });

            var swatches = new ColourSwatches();
            AutomationProperties.SetName(swatches, $"{ConnectorName(zone)} colour");
            swatches.Picked += (_, hex) => SetConnectorColour(zone, hex);
            c.Colours = swatches;
            rows.Add(new SettingsRow { Header = "Colour", Content = swatches });
        }
        else
        {
            var use = new Button { Content = "Use colours" };
            AutomationProperties.SetName(use, "Use colours on all connectors");
            use.Click += (_, _) => UseColours();
            rows.Add(new SettingsRow
            {
                Header = "Its own colour",
                Description = "Effects play on every connector together. Use colours to give each one its own.",
                Content = use,
            });
        }

        var box = new TextBox { Text = App.Settings.GetUserZoneName(Device.Id, zone) ?? "", PlaceholderText = CatalogName(zone), Width = 240 };
        box.KeyDown += (_, e) =>
        {
            if (e.Key == VirtualKey.Enter)
            {
                Rename(c, box.Text);
                e.Handled = true;
            }
        };
        box.LostFocus += (_, _) => Rename(c, box.Text);
        rows.Add(new SettingsRow { Header = "Name", Description = "What is plugged in here, such as \"Front fans\"", Content = box });

        if (Device.Summary.Caps.Direct)
        {
            var find = new Button { Content = "Light it up" };
            AutomationProperties.SetName(find, $"Light up only {ConnectorName(zone)}");
            find.Click += (_, _) => FindAsync(c).SafeFireAndForget("Find a connector");
            c.Find = find;
            rows.Add(new SettingsRow
            {
                Header = "Find this connector",
                Description = $"Lights up only this connector for {FindSeconds:0} seconds. If nothing lights up, nothing is plugged in.",
                Content = find,
            });
        }
        c.Row.Items = rows;
    }

    private SettingsRow WrongCountRow()
    {
        var row = SettingsRow.Link("Wrong number of lights?", "How to set the real number", Glyphs.Help, () => ShowWrongCountAsync().SafeFireAndForget("Light count help"));
        return row;
    }

    // ------------------------------------------------------------------ live state

    public override void UpdateLook()
    {
        if (_connectors.Count == 0)
        {
            return;
        }
        var device = Device;
        _updating = true;
        try
        {
            var canRestore = BoardConnectors.CanRestore(device.Zones, device.Source);
            foreach (var c in _connectors)
            {
                FillConnector(c);
                if (c.Switch is not null)
                {
                    c.Switch.IsOn = DevicePreview.IsZoneLit(device.Zones, device.Source, c.Zone.Name);
                }
                if (c.Colours is not null)
                {
                    var colours = DevicePreview.StaticZoneColors(device.Zones, device.Source, c.Zone.Name);
                    c.Colours.Current = colours is { Count: > 0 } && colours.Distinct(StringComparer.OrdinalIgnoreCase).Count() == 1 && !IsBlack(colours[0])
                        ? colours[0]
                        : null;
                }
                if (c.Find is not null)
                {
                    c.Find.IsEnabled = canRestore && !_finding;
                }
                var text = ZonePreviewText(c.Zone, device);
                if (c.Strip.Description != text)
                {
                    c.Strip.Description = text;
                }
            }
        }
        finally
        {
            _updating = false;
        }
    }

    /// <summary>The connector's preview for screen readers: its own colour when the board shows colours.</summary>
    private static string ZonePreviewText(ZoneSummary zone, DeviceItem device)
    {
        if (DevicePreview.StaticZoneColors(device.Zones, device.Source, zone.Name) is { Count: > 0 } colours
            && colours.Distinct(StringComparer.OrdinalIgnoreCase).Count() == 1)
        {
            var words = IsBlack(colours[0]) ? "off" : ColorNames.Describe(colours[0]).ToLowerInvariant();
            return $"Preview: {BoardConnectors.LightCount(zone.LedCount)}, {words}";
        }
        return DevicePreview.PreviewText(zone.LedCount, device.Source, App.Store.Effects);
    }

    public override void RenderPreview(double timeSeconds)
    {
        if (_connectors.Count == 0)
        {
            return;
        }
        // Lights stay visible at low brightness; the brightness slider says how bright they are.
        var device = Device;
        var shown = device.Source is OffSource ? 0f : 0.45f + 0.55f * Math.Clamp(device.Brightness, 0f, 1f);
        _frame.Render(device.Zones, device.Source, shown, timeSeconds);
        foreach (var c in _connectors)
        {
            if (_frame.ByZone.TryGetValue(c.Zone.Name, out var colours))
            {
                c.Strip.SetColors(colours);
            }
        }
    }

    public override bool SelectFromPicture(string binds)
    {
        if (!binds.StartsWith("zone:", StringComparison.Ordinal))
        {
            return false;
        }
        var zone = binds[5..];
        if (_connectors.FirstOrDefault(c => string.Equals(c.Zone.Name, zone, StringComparison.OrdinalIgnoreCase)) is not { } c)
        {
            return false;
        }
        c.Row.IsExpanded = true;
        c.Row.StartBringIntoView(new BringIntoViewOptions { VerticalAlignmentRatio = 0.3, AnimationDesired = PreviewTimer.AnimationsEnabled });
        c.Row.Focus(FocusState.Keyboard);
        return true;
    }

    // ------------------------------------------------------------------ changing one connector

    private static bool IsBlack(string hex) => ColorUtil.TryParseHex(hex, out var r, out var g, out var b) && r + g + b == 0;

    private float LitBrightness => Device.Brightness > 0 ? Device.Brightness : 1f;

    private void Post(string what, Func<OrlumClient, CancellationToken, Task<MutationResult>> send) =>
        _throttle?.Post(async ct => App.Shell.ReportMutation(await send(App.Connection.RequireClient(), ct), what));

    private void SetConnectorColour(string zone, string hex)
    {
        if (_updating)
        {
            return;
        }
        var selector = BoardConnectors.ZoneSelector(Device.Id, zone);
        var brightness = LitBrightness;
        Post("Colour", (client, ct) => client.SetColorAsync(selector, hex, brightness, wait: false, ct: ct));
        App.Shell.Announce($"{ConnectorName(zone)} {ColorNames.Describe(hex).ToLowerInvariant()}");
    }

    private void SetConnectorOn(Connector c, bool on)
    {
        var device = Device;
        var zone = c.Zone.Name;
        var key = $"{device.Id}/{zone}";
        string colour;
        if (on)
        {
            colour = OffColours.GetValueOrDefault(key)
                ?? device.Zones.Select(z => DevicePreview.StaticZoneColors(device.Zones, device.Source, z.Name)?.FirstOrDefault(x => !IsBlack(x))).FirstOrDefault(x => x is not null)
                ?? "#fff1dc";
        }
        else
        {
            if (DevicePreview.StaticZoneColors(device.Zones, device.Source, zone)?.FirstOrDefault(x => !IsBlack(x)) is { } current)
            {
                OffColours[key] = current;
            }
            colour = "#000000";
        }
        var selector = BoardConnectors.ZoneSelector(device.Id, zone);
        var brightness = LitBrightness;
        Post(on ? "Connector on" : "Connector off", (client, ct) => client.SetColorAsync(selector, colour, brightness, wait: false, ct: ct));
        App.Shell.Announce(on ? $"{ConnectorName(zone)} on" : $"{ConnectorName(zone)} off");
    }

    /// <summary>Show one colour on the whole board (the effect's colour), so each connector can then get its own.</summary>
    private void UseColours()
    {
        var device = Device;
        var colour = device.Source switch
        {
            EffectSource e when e.Params.TryGetValue("color", out var v) && v.ValueKind == System.Text.Json.JsonValueKind.String => v.GetString()!,
            EffectSource e when e.Params.TryGetValue("colors", out var v) && v.ValueKind == System.Text.Json.JsonValueKind.Array && v.GetArrayLength() > 0 => v[0].GetString() ?? "#fff1dc",
            HardwareModeSource { Params.Colors: [var c, ..] } => c,
            _ => "#fff1dc",
        };
        var id = device.Id;
        var brightness = LitBrightness;
        Post("Colours", (client, ct) => client.SetColorAsync(id, colour, brightness, wait: false, ct: ct));
        App.Shell.Announce($"All connectors {ColorNames.Describe(colour).ToLowerInvariant()}");
    }

    private void Rename(Connector c, string text)
    {
        var zone = c.Zone.Name;
        var name = string.IsNullOrWhiteSpace(text) ? null : text.Trim();
        if (name == App.Settings.GetUserZoneName(Device.Id, zone) || name == CatalogName(zone) && App.Settings.GetUserZoneName(Device.Id, zone) is null)
        {
            return;
        }
        App.Settings.SetUserZoneName(Device.Id, zone, name == CatalogName(zone) ? null : name);
        var shown = ConnectorName(zone);
        c.Row.Header = shown;
        c.Row.Description = BoardConnectors.Description(c.OnPicture?.Label, shown, c.Zone.LedCount);
        if (c.Switch is not null)
        {
            AutomationProperties.SetName(c.Switch, $"{shown} lights");
        }
        if (c.Colours is not null)
        {
            AutomationProperties.SetName(c.Colours, $"{shown} colour");
        }
        if (c.Find is not null)
        {
            AutomationProperties.SetName(c.Find, $"Light up only {shown}");
        }
        // The picture's labels and the lighting editor read the names from the art.
        var names = new Dictionary<string, string>(Art.ZoneNames ?? new Dictionary<string, string>(), StringComparer.Ordinal) { [zone] = shown };
        Art.ZoneNames = names;
        App.Shell.Announce($"Renamed to {shown}");
    }

    /// <summary>Light up only this connector for a moment, then put the board's look back.</summary>
    private async Task FindAsync(Connector c)
    {
        var device = Device;
        var before = device.Source;
        var brightness = LitBrightness;
        if (_finding || !BoardConnectors.CanRestore(device.Zones, before))
        {
            return;
        }
        _finding = true;
        UpdateLook();
        _throttle?.CancelPending();
        var name = ConnectorName(c.Zone.Name);
        try
        {
            var client = App.Connection.RequireClient();
            try
            {
                await client.OffAsync(device.Id);
                await client.SetColorAsync(BoardConnectors.ZoneSelector(device.Id, c.Zone.Name), "#ffffff", 1f);
                App.Shell.Announce($"{name} is lit for {FindSeconds:0} seconds");
                await Task.Delay(TimeSpan.FromSeconds(FindSeconds));
            }
            catch (OrlumException ex)
            {
                App.Shell.ShowError($"Couldn't light up {name}", ex);
            }
            // Put the look back, unless something else changed the lights meanwhile.
            if (device.Source is StaticSource or OffSource)
            {
                var r = before is OffSource
                    ? await client.OffAsync(device.Id)
                    : await MasterLights.ApplyLookAsync(client, device, before, brightness);
                if (r is not null)
                {
                    App.Shell.ReportMutation(r, "Lights back");
                }
            }
        }
        catch (OrlumException ex)
        {
            App.Shell.ShowError("Couldn't put the lights back", ex);
        }
        finally
        {
            _finding = false;
            UpdateLook();
        }
    }

    // ------------------------------------------------------------------ "Wrong number of lights?"

    /// <summary>The copyable resize command for one connector, with a placeholder for the count.</summary>
    internal static string ResizeCommand(string deviceId, string zone) => $"orlum zone resize \"{deviceId}\" \"{zone}\" <number of lights>";

    private async Task ShowWrongCountAsync()
    {
        var device = Device;
        var content = new StackPanel { Spacing = 12, MaxWidth = 560 };
        content.Children.Add(Paragraph(
            "Lights plugged into the board can't tell your PC how many lights they have, so Orlum starts with a typical number. "
            + "If colours or effects don't line up, set the real number from a terminal opened as administrator. "
            + "Count the lights, or look the number up on the box."));
        if (App.Capabilities.HasZoneResize)
        {
            content.Children.Add(Paragraph("Copy the command for the connector, replace <number of lights> with the real number, and run it. This page updates by itself."));
            foreach (var zone in device.Zones)
            {
                content.Children.Add(CommandBlock(device.Id, zone));
            }
        }
        else
        {
            content.Children.Add(Paragraph("The Orlum service on this PC is too old to change light counts. Update Orlum first."));
        }
        var dialog = new ContentDialog
        {
            XamlRoot = Context.Owner.XamlRoot,
            Title = "Wrong number of lights?",
            Content = new ScrollViewer { Content = content, VerticalScrollBarVisibility = ScrollBarVisibility.Auto },
            CloseButtonText = "Close",
            DefaultButton = ContentDialogButton.Close,
            RequestedTheme = Context.Owner.ActualTheme,
        };
        try
        {
            await dialog.ShowAsync();
        }
        catch (Exception ex)
        {
            AppLog.Error("Showing the light count help", ex); // e.g. another dialog is already open
        }
    }

    private static TextBlock Paragraph(string text) =>
        new() { Text = text, TextWrapping = TextWrapping.Wrap, Style = UiFactory.S(Res.TextStyle.Body) };

    private StackPanel CommandBlock(string deviceId, ZoneSummary zone)
    {
        var name = ConnectorName(zone.Name);
        var command = ResizeCommand(deviceId, zone.Name);
        var box = new TextBox { Text = command, IsReadOnly = true, FontFamily = new FontFamily("Cascadia Mono, Consolas"), TextWrapping = TextWrapping.Wrap };
        AutomationProperties.SetName(box, $"Command for {name}");
        var copy = new Button { Content = "Copy", VerticalAlignment = VerticalAlignment.Top };
        AutomationProperties.SetName(copy, $"Copy the command for {name}");
        copy.Click += (_, _) =>
        {
            var package = new DataPackage();
            package.SetText(command);
            Clipboard.SetContent(package);
            App.Shell.Announce($"Copied the command for {name}");
            copy.Content = "Copied";
        };
        var line = new Grid { ColumnSpacing = 8 };
        line.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        line.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        line.Children.Add(box);
        Grid.SetColumn(copy, 1);
        line.Children.Add(copy);
        var block = new StackPanel { Spacing = 4 };
        block.Children.Add(new TextBlock { Text = $"{name} (now {BoardConnectors.LightCount(zone.LedCount)})", Style = UiFactory.S(Res.TextStyle.Label) });
        block.Children.Add(line);
        return block;
    }

    protected override void Dispose(bool disposing)
    {
        if (disposing)
        {
            _throttle?.Dispose();
            _throttle = null;
            if (_picture)
            {
                Art.ConnectorValues = null;
                Art.SelectedItemId = null;
            }
        }
        base.Dispose(disposing);
    }
}
