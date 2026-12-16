// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Globalization;
using System.Text.Json;
using Orlum.App.Controls;
using Orlum.App.Services;
using Orlum.App.Views.Sections;
using Orlum.Client;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;

namespace Orlum.App.Views.DevicePanels;

/// <summary>
/// The Light strip page layout (design sample "Light strip B"): the strip drawn light by light with what it is playing
/// under it, then effects as tiles with a small preview (choosing one plays it at once) and only the few settings that
/// matter (speed, colour), next to the lights panel. Built-in effects the strip runs by itself are tiles too.
/// </summary>
internal sealed class StripPanel : DevicePanel
{
    private const string SolidTile = StripEffects.SolidTile;

    private readonly List<(Button Tile, string Key)> _tiles = [];
    private readonly List<Action> _settingSync = [];
    private StripView? _stripView;
    private TextBlock? _playing;
    private TextBlock? _playingNote;
    private TextBlock? _brightness;
    private ContentControl? _settings;
    private string? _settingsFor;
    private LatestWinsThrottle<Func<CancellationToken, Task>>? _throttle;
    private bool _updating;
    private DeviceSidePanel? _side;

    public StripPanel(DevicePanelContext context)
        : base(context)
    {
    }

    public override bool DrawsStage => Built;

    public override bool ShowsLightCount => Built;

    private static string EffectName(string id) =>
        StripEffects.Words(id)?.Name ?? DevicePreview.EffectName(id, App.Store.Effects);

    // ------------------------------------------------------------------ layout

    protected override bool Build(DevicePagePlan plan)
    {
        var device = Device;
        Art.ShowCallouts = false;
        _throttle = UiThrottle.WarnOnFailure(Context.Owner.DispatcherQueue, "Couldn't change the strip lights");

        Context.Stage.Content = BuildStage(device);

        var left = new StackPanel { Spacing = 12 };
        if (device.Zones.Count > 0)
        {
            var effects = BuildEffectTiles(device);
            if (effects is not null)
            {
                left.Children.Add(effects);
                Context.Register("lighting", "Effects", effects);
                _settings = new ContentControl { HorizontalContentAlignment = HorizontalAlignment.Stretch, IsTabStop = false };
                left.Children.Add(_settings);
            }
        }
        foreach (var section in plan.Sections.Where(s => s.Kind is not (DeviceSectionKind.Lighting or DeviceSectionKind.Battery)))
        {
            foreach (var built in PropertySections.Build(section, device.Id, Kind, Context.Bindings))
            {
                Context.AddTo(left, built);
            }
        }

        _side = new DeviceSidePanel(Context, moreLighting: null);
        Context.Sections.Children.Add(UiFactory.SideBySide(left, _side.Element));
        UpdateLook();
        return true;
    }

    /// <summary>The strip, then lights, what it plays and brightness in big words (on and off is the lights switch beside).</summary>
    private StackPanel BuildStage(DeviceItem device)
    {
        _stripView = new StripView();
        var lights = device.Zones.Sum(z => Math.Max(0, z.LedCount));

        var (lightsBlock, lightsValue, lightsNote) = UiFactory.Fact("LIGHTS");
        lightsValue.Text = lights.ToString(CultureInfo.CurrentCulture);
        lightsNote.Text = device.Zones.Count > 1 ? $"In {device.Zones.Count} parts" : "On one strip";
        AutomationProperties.SetName(lightsBlock, $"{lights} lights");
        var (playingBlock, playing, playingNote) = UiFactory.Fact("PLAYING");
        var (brightBlock, bright, _) = UiFactory.Fact("BRIGHTNESS");
        _playing = playing;
        _playingNote = playingNote;
        _brightness = bright;

        var facts = new Grid { ColumnSpacing = 24, Margin = new Thickness(0, 14, 0, 0) };
        var blocks = new FrameworkElement[] { lightsBlock, playingBlock, brightBlock };
        for (var i = 0; i < blocks.Length; i++)
        {
            facts.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            Grid.SetColumn(blocks[i], i);
            facts.Children.Add(blocks[i]);
        }

        var stage = new StackPanel { Margin = new Thickness(6, 0, 6, 4) };
        stage.Children.Add(_stripView);
        stage.Children.Add(facts);
        UpdateFacts();
        return stage;
    }

    /// <summary>
    /// One tile per effect the strip can play (Orlum's effects when it takes colours from the PC, then its own built-in
    /// effects). Null when there is nothing to choose.
    /// </summary>
    private Border? BuildEffectTiles(DeviceItem device)
    {
        var tiles = new List<Button>();
        var orderedIds = StripEffects.Order;
        if (device.Summary.Caps.Direct)
        {
            var effects = App.Store.Effects
                .OrderBy(e => Array.IndexOf(orderedIds, e.Id) is var i and >= 0 ? i : orderedIds.Length)
                .ToList();
            if (effects.All(e => e.Id != EffectPreview.StaticId))
            {
                tiles.Add(EffectTile(SolidTile, "Solid", "One colour", SolidTile));
            }
            foreach (var e in effects)
            {
                var words = StripEffects.Words(e.Id);
                tiles.Add(EffectTile(e.Id, words?.Name ?? e.Name, words?.Caption ?? e.Description, e.Id));
            }
        }
        // The strip's own effects: tiles when Orlum can't play its effects on it, else a small row under the tiles
        // (they look like Orlum's but run on the strip, also without the PC).
        var modes = device.Modes.Where(m => !string.Equals(m, "Direct", StringComparison.OrdinalIgnoreCase)).ToList();
        FrameworkElement? builtIn = null;
        if (tiles.Count == 0)
        {
            foreach (var mode in modes)
            {
                tiles.Add(EffectTile("mode:" + mode, ParamEditor.FormatOptionLabel(mode), "Runs on the strip by itself", null));
            }
        }
        else if (modes.Count > 0)
        {
            var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6, Margin = new Thickness(0, 16, 0, 0) };
            var label = UiFactory.Caption("Built into the strip");
            label.VerticalAlignment = VerticalAlignment.Center;
            label.Margin = new Thickness(0, 0, 6, 0);
            row.Children.Add(label);
            foreach (var mode in modes)
            {
                var name = ParamEditor.FormatOptionLabel(mode);
                var chip = new Button { Content = name, Padding = new Thickness(12, 4, 12, 5), CornerRadius = new CornerRadius(14), MinHeight = 0, Tag = "chip" };
                AutomationProperties.SetName(chip, $"{name}, built into the strip");
                ToolTipService.SetToolTip(chip, "Runs on the strip by itself, also when the PC is off");
                chip.Click += (_, _) => PlayTile("mode:" + mode, name);
                _tiles.Add((chip, "mode:" + mode));
                row.Children.Add(chip);
            }
            builtIn = new ScrollViewer { Content = row, HorizontalScrollBarVisibility = ScrollBarVisibility.Auto, VerticalScrollBarVisibility = ScrollBarVisibility.Disabled, HorizontalScrollMode = ScrollMode.Auto, VerticalScrollMode = ScrollMode.Disabled };
        }
        if (tiles.Count == 0)
        {
            return null;
        }

        var grid = new Grid { ColumnSpacing = 10, RowSpacing = 10, Margin = new Thickness(0, 14, 0, 0) };
        UiFactory.LayTiles(grid, tiles, width => width >= 600 ? 3 : width >= 360 ? 2 : 1, 700);

        var title = new TextBlock { Text = "Effects", Style = UiFactory.S("LsBodyStrongTextStyle") };
        AutomationProperties.SetHeadingLevel(title, AutomationHeadingLevel.Level2);
        var caption = UiFactory.Caption("Choose one and the strip plays it at once.");
        caption.TextWrapping = TextWrapping.Wrap;
        caption.Margin = new Thickness(0, 2, 0, 0);
        var panel = new StackPanel();
        panel.Children.Add(title);
        panel.Children.Add(caption);
        panel.Children.Add(grid);
        if (builtIn is not null)
        {
            panel.Children.Add(builtIn);
        }
        var card = UiFactory.Surface(panel, new Thickness(20, 16, 20, 20));
        AutomationProperties.SetName(card, "Effects");
        return card;
    }

    /// <param name="key">Effect id, <see cref="SolidTile"/> or <c>mode:&lt;name&gt;</c>.</param>
    /// <param name="previewId">Effect drawn in the tile's preview; null for built-in effects (no preview).</param>
    private Button EffectTile(string key, string name, string caption, string? previewId)
    {
        var tile = StripEffects.Tile(name, caption, previewId, iconWithoutPreview: true, () => PlayTile(key, name));
        tile.Tag = key;
        _tiles.Add((tile, key));
        return tile;
    }

    // ------------------------------------------------------------------ playing

    /// <summary>The tile key the device's look matches, or null (off, several colours, set by another app).</summary>
    private string? CurrentTile() => Device.Source switch
    {
        StaticSource s when s.Colors.Count > 0 && s.Colors.Distinct(StringComparer.OrdinalIgnoreCase).Count() == 1 && !IsBlackHex(s.Colors[0]) => SolidTile,
        EffectSource e => e.EffectId,
        HardwareModeSource h => "mode:" + h.ModeName,
        _ => null,
    };

    private static bool IsBlackHex(string hex) =>
        ColorUtil.TryParseHex(hex, out var r, out var g, out var b) && r == 0 && g == 0 && b == 0;

    private float StripBrightness => Device.Source is null or OffSource || Device.Brightness <= 0 ? 1f : Device.Brightness;

    /// <summary>The colour the strip shows now (solid or the effect's colour), for the next effect that takes one.</summary>
    private string StripColour() => Device.Source switch
    {
        StaticSource { Colors.Count: > 0 } s when !IsBlackHex(s.Colors[0]) => s.Colors[0],
        EffectSource e when e.Params.TryGetValue("color", out var c) && c.ValueKind == JsonValueKind.String => c.GetString()!,
        EffectSource e when e.Params.TryGetValue("colors", out var cs) && cs.ValueKind == JsonValueKind.Array && cs.GetArrayLength() > 0 => cs[0].GetString()!,
        _ => "#1f5bff",
    };

    private void PlayTile(string key, string name)
    {
        var id = Device.Id;
        var brightness = StripBrightness;
        if (key.StartsWith("mode:", StringComparison.Ordinal))
        {
            var mode = key[5..];
            RunAsync(async ct => await App.Connection.RequireClient().SetModeAsync(id, mode, ct: ct), name).SafeFireAndForget("Strip lighting");
        }
        else if (key == SolidTile)
        {
            var colour = StripColour();
            RunAsync(async ct => await App.Connection.RequireClient().SetColorAsync(id, colour, brightness, wait: false, ct: ct), name).SafeFireAndForget("Strip lighting");
        }
        else
        {
            var p = DefaultParams(key);
            RunAsync(async ct => await App.Connection.RequireClient().SetEffectAsync(id, key, p, brightness, wait: false, ct: ct), name).SafeFireAndForget("Strip lighting");
        }
        App.Shell.Announce($"Strip lights: {name}");
    }

    /// <summary>Settings for an effect just chosen: the current ones if it is already playing, else its defaults with the strip's colour.</summary>
    private Dictionary<string, object?> DefaultParams(string effectId)
    {
        if (Device.Source is EffectSource e && e.EffectId == effectId)
        {
            return e.Params.ToDictionary(kv => kv.Key, kv => (object?)kv.Value, StringComparer.Ordinal);
        }
        var p = new Dictionary<string, object?>(StringComparer.Ordinal);
        var colour = StripColour();
        switch (effectId)
        {
            case EffectPreview.BreathingId:
                p["color"] = colour;
                break;
            case EffectPreview.GradientId:
                p["colors"] = new[] { colour, string.Equals(colour, "#ff7a00", StringComparison.OrdinalIgnoreCase) ? "#1f5bff" : "#ff7a00" };
                p["speed"] = 0.1;
                break;
        }
        return p;
    }

    private async Task RunAsync(Func<CancellationToken, Task<MutationResult>> call, string what)
    {
        _throttle?.CancelPending();
        try
        {
            var r = await call(CancellationToken.None);
            App.Shell.ReportMutation(r, what);
        }
        catch (OrlumException ex)
        {
            App.Shell.ShowError($"Couldn't start {what}", ex);
        }
    }

    /// <summary>Change one setting of the effect that is playing (throttled: sliders and quick clicks send the latest only).</summary>
    private void SetParam(string key, object value, string what)
    {
        if (Device.Source is not EffectSource e || _throttle is null)
        {
            return;
        }
        var p = e.Params.ToDictionary(kv => kv.Key, kv => (object?)kv.Value, StringComparer.Ordinal);
        p[key] = value;
        var id = Device.Id;
        var effect = e.EffectId;
        var brightness = StripBrightness;
        _throttle.Post(async ct =>
        {
            var r = await App.Connection.RequireClient().SetEffectAsync(id, effect, p, brightness, wait: false, ct: ct);
            App.Shell.ReportMutation(r, what);
        });
    }

    // ------------------------------------------------------------------ the chosen effect's settings

    /// <summary>Speeds offered (slow, medium, fast) as the effect's own setting: seconds per cycle, or cycles per second.</summary>
    internal static (string Key, double[] Values, string[] Labels)? SpeedSetting(string effectId) => effectId switch
    {
        EffectPreview.BreathingId => ("period_s", [6, 4, 2], ["Slow", "Medium", "Fast"]),
        EffectPreview.RainbowWaveId => ("period_s", [10, 5, 2.5], ["Slow", "Medium", "Fast"]),
        EffectPreview.SpectrumCycleId => ("period_s", [20, 10, 4], ["Slow", "Medium", "Fast"]),
        EffectPreview.GradientId => ("speed", [0, 0.1, 0.3], ["Still", "Slow", "Fast"]),
        _ => null,
    };

    private static double? ParamNumber(EffectSource e, string key) =>
        e.Params.TryGetValue(key, out var v) && v.ValueKind == JsonValueKind.Number ? v.GetDouble() : null;

    internal static int NearestIndex(double[] values, double value)
    {
        var best = 0;
        for (var i = 1; i < values.Length; i++)
        {
            if (Math.Abs(values[i] - value) < Math.Abs(values[best] - value))
            {
                best = i;
            }
        }
        return best;
    }

    /// <summary>Rebuild the settings card when the effect changed; otherwise only bring its controls up to date.</summary>
    private void UpdateSettings()
    {
        if (_settings is null)
        {
            return;
        }
        var key = CurrentTile();
        if (key != _settingsFor)
        {
            _settingsFor = key;
            _settingSync.Clear();
            _settings.Content = BuildSettings(key);
        }
        _updating = true;
        foreach (var sync in _settingSync)
        {
            sync();
        }
        _updating = false;
    }

    private StackPanel? BuildSettings(string? key)
    {
        if (key is null || key.StartsWith("mode:", StringComparison.Ordinal))
        {
            return null;
        }
        var group = new SettingsGroup();
        var name = EffectName(key == SolidTile ? EffectPreview.StaticId : key);
        AutomationProperties.SetName(group, $"{name} settings");

        if (key == SolidTile)
        {
            group.Items.Add(new SettingsRow { Header = "Colour", Content = Swatches(StripColour, (hex, colourName) =>
            {
                if (_throttle is not null)
                {
                    var id = Device.Id;
                    var brightness = StripBrightness;
                    _throttle.Post(async ct =>
                    {
                        var r = await App.Connection.RequireClient().SetColorAsync(id, hex, brightness, wait: false, ct: ct);
                        App.Shell.ReportMutation(r, "Colour");
                    });
                    App.Shell.Announce($"Strip lights {colourName}");
                }
            }) });
        }
        else
        {
            if (key == EffectPreview.BreathingId)
            {
                group.Items.Add(new SettingsRow { Header = "Colour", Content = Swatches(StripColour, (hex, _) => SetParam("color", hex, "Colour")) });
            }
            if (key == EffectPreview.GradientId)
            {
                for (var i = 0; i < 2; i++)
                {
                    var at = i;
                    string Current() => Device.Source is EffectSource { } e && e.Params.TryGetValue("colors", out var cs)
                        && cs.ValueKind == JsonValueKind.Array && cs.GetArrayLength() > at ? cs[at].GetString() ?? "" : "";
                    group.Items.Add(new SettingsRow
                    {
                        Header = at == 0 ? "From" : "To",
                        Description = at == 0 ? "The colour at light 1" : "The colour at the far end",
                        Content = Swatches(Current, (hex, _) =>
                        {
                            if (Device.Source is not EffectSource e || !e.Params.TryGetValue("colors", out var cs) || cs.ValueKind != JsonValueKind.Array)
                            {
                                return;
                            }
                            var colours = cs.EnumerateArray().Select(c => c.GetString() ?? "#000000").ToArray();
                            if (at < colours.Length)
                            {
                                colours[at] = hex;
                                SetParam("colors", colours, "Colours");
                            }
                        }),
                    });
                }
            }
            if (SpeedSetting(key) is { } speed)
            {
                var seg = new SegmentedControl();
                foreach (var l in speed.Labels)
                {
                    seg.Items.Add(l);
                }
                AutomationProperties.SetName(seg, "Speed");
                seg.SelectionChanged += (_, _) =>
                {
                    if (!_updating && seg.SelectedIndex >= 0)
                    {
                        SetParam(speed.Key, speed.Values[seg.SelectedIndex], "Speed");
                    }
                };
                _settingSync.Add(() =>
                {
                    if (Device.Source is EffectSource e)
                    {
                        var v = ParamNumber(e, speed.Key);
                        seg.SelectedIndex = v is { } value ? NearestIndex(speed.Values, value) : speed.Key == "speed" ? 0 : 1;
                    }
                });
                group.Items.Add(new SettingsRow { Header = "Speed", Content = seg });
            }
        }
        if (group.Items.Count == 0)
        {
            return null;
        }
        var label = UiFactory.SmallLabel(name.ToUpperInvariant());
        label.Margin = new Thickness(4, 4, 0, 8);
        AutomationProperties.SetAccessibilityView(label, AccessibilityView.Raw);
        var panel = new StackPanel();
        panel.Children.Add(label);
        panel.Children.Add(group);
        return panel;
    }

    /// <summary>Quick colours and "another colour"; the one in use is ringed.</summary>
    private StackPanel Swatches(Func<string> current, Action<string, string> pick)
    {
        var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6 };
        var swatches = new List<Button>();
        foreach (var (name, hex) in QuickColours.Standard)
        {
            var b = UiFactory.Swatch(name, hex, () => pick(hex, name.ToLowerInvariant()));
            swatches.Add(b);
            row.Children.Add(b);
        }
        row.Children.Add(UiFactory.CustomColourButton(pick, "Use"));
        _settingSync.Add(() => UiFactory.MarkSwatches(swatches, current(), Context.Owner));
        return row;
    }

    // ------------------------------------------------------------------ live state

    /// <summary>Facts, the ringed tile, the settings card and the side panel from the device's current look.</summary>
    public override void UpdateLook()
    {
        if (_playing is not null)
        {
            UpdateFacts();
            var current = CurrentTile();
            foreach (var (tile, key) in _tiles)
            {
                var on = key == current;
                var chip = (string?)tile.Tag == "chip";
                tile.BorderThickness = new Thickness(on ? 2 : 1);
                tile.BorderBrush = on ? ThemeBrushes.Resolve(Context.Owner, "LsAccentBrush") : ThemeBrushes.Resolve(Context.Owner, "LsCardStrokeBrush");
                tile.Padding = chip ? (on ? new Thickness(11, 3, 11, 4) : new Thickness(12, 4, 12, 5))
                    : on ? new Thickness(11, 11, 11, 9) : new Thickness(12, 12, 12, 10);
                AutomationProperties.SetItemStatus(tile, on ? "Playing" : "");
            }
            UpdateSettings();
        }
        _side?.Update();
    }

    private void UpdateFacts()
    {
        if (_playing is null || _playingNote is null || _brightness is null)
        {
            return;
        }
        var device = Device;
        var source = device.Source;
        var off = source is OffSource || CurrentTile() is null && source is StaticSource s && s.Colors.All(IsBlackHex);
        (_playing.Text, _playingNote.Text) = source switch
        {
            null => ("Not set", "Not set by Orlum"),
            _ when off => ("Off", "The lights are off"),
            StaticSource st when CurrentTile() == SolidTile => ("Solid", ColorNames.Describe(st.Colors[0])),
            StaticSource => ("Your colours", "Several colours"),
            EffectSource e => (EffectName(e.EffectId), EffectNote(e)),
            HardwareModeSource h => (ParamEditor.FormatOptionLabel(h.ModeName), "Built-in effect"),
            _ => (DevicePreview.Describe(source, App.Store.Effects), ""),
        };
        _brightness.Text = off ? "—" : string.Create(CultureInfo.CurrentCulture, $"{Math.Round(device.Brightness * 100)}%");
        if (_playing.Parent is FrameworkElement block)
        {
            AutomationProperties.SetName(block, $"Playing {_playing.Text}, {_playingNote.Text}");
        }
    }

    private static string EffectNote(EffectSource e)
    {
        var parts = new List<string>();
        if (SpeedSetting(e.EffectId) is { } speed)
        {
            var v = ParamNumber(e, speed.Key);
            var label = v is { } value ? speed.Labels[NearestIndex(speed.Values, value)] : speed.Key == "speed" ? speed.Labels[0] : "Medium";
            parts.Add(label == "Still" ? "Still" : $"{label} speed");
        }
        if (e.Params.TryGetValue("color", out var c) && c.ValueKind == JsonValueKind.String && c.GetString() is { } hex)
        {
            parts.Insert(0, ColorNames.Describe(hex));
        }
        return string.Join(" · ", parts);
    }

    public override void RenderPreview(double timeSeconds)
    {
        if (_stripView is null)
        {
            return;
        }
        // Lights stay visible at low brightness: the strip shows the colour, the facts say how bright it is.
        var lit = Device.Source is not OffSource;
        var shown = lit ? 0.45f + 0.55f * Math.Clamp(Device.Brightness, 0f, 1f) : 0f;
        var frame = DevicePreview.ZoneColors(Device.Zones, Device.Source, shown, timeSeconds);
        var colours = new List<Windows.UI.Color>();
        foreach (var z in Device.Zones)
        {
            if (frame.TryGetValue(z.Name, out var c))
            {
                colours.AddRange(c);
            }
        }
        _stripView.SetColors(colours);
        var text = DevicePreview.PreviewText(colours.Count, Device.Source, App.Store.Effects);
        if (_stripView.Description != text)
        {
            _stripView.Description = text;
        }
    }

    protected override void Dispose(bool disposing)
    {
        if (disposing)
        {
            _throttle?.Dispose();
            _throttle = null;
            _side?.Dispose();
        }
        base.Dispose(disposing);
    }
}
