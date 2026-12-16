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
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

namespace Orlum.App.Views;

/// <summary>
/// The Light strip page layout (design sample "Light strip B"): the strip drawn light by light with what it is playing
/// under it, then effects as tiles with a small preview (choosing one plays it at once) and only the few settings that
/// matter (speed, colour), next to the lights panel. Built-in effects the strip runs by itself are tiles too.
/// </summary>
public sealed partial class DevicePage
{
    private const string SolidTile = "static";

    private bool IsStrip => _kind == DeviceKinds.LedStrip;

    // Built per page build (BuildStrip); cleared by DisposeStrip.
    private StripView? _stripView;
    private TextBlock? _stripPlaying;
    private TextBlock? _stripPlayingNote;
    private TextBlock? _stripBrightness;
    private readonly List<(Button Tile, string Key)> _stripTiles = [];
    private ContentControl? _stripSettings;
    private string? _stripSettingsFor;
    private readonly List<Action> _stripSettingSync = [];
    private LatestWinsThrottle<Func<CancellationToken, Task>>? _stripThrottle;
    private bool _stripUpdating;

    private void DisposeStrip()
    {
        _stripThrottle?.Dispose();
        _stripThrottle = null;
        _stripView = null;
        _stripPlaying = null;
        _stripPlayingNote = null;
        _stripBrightness = null;
        _stripTiles.Clear();
        _stripSettings = null;
        _stripSettingsFor = null;
        _stripSettingSync.Clear();
    }

    /// <summary>Plain names and one-line captions for the built-in effects; others use their own name and description.</summary>
    internal static (string Name, string Caption)? StripEffectWords(string id) => id switch
    {
        EffectPreview.StaticId => ("Solid", "One colour"),
        EffectPreview.BreathingId => ("Breathing", "Fades in and out"),
        EffectPreview.RainbowWaveId => ("Rainbow wave", "Colours run along"),
        EffectPreview.SpectrumCycleId => ("Colour cycle", "All lights change together"),
        EffectPreview.GradientId => ("Two-colour fade", "From one end to the other"),
        _ => null,
    };

    private static string StripEffectName(string id) =>
        StripEffectWords(id)?.Name ?? DevicePreview.EffectName(id, App.Store.Effects);

    // ------------------------------------------------------------------ layout

    private void BuildStrip(DevicePagePlan plan)
    {
        DisposeMouse();
        var device = _device!;
        Art.ShowCallouts = false;
        _stripThrottle = new LatestWinsThrottle<Func<CancellationToken, Task>>(TimeSpan.FromMilliseconds(50), (work, ct) => work(ct),
            ex => DispatcherQueue.TryEnqueue(() => App.Shell.ShowMessage(InfoBarSeverity.Warning, "Couldn't change the strip lights", ex.Message)));

        KeyboardHost.Content = BuildStripStage(device);

        var left = new StackPanel { Spacing = 12 };
        if (device.Zones.Count > 0)
        {
            var effects = BuildEffectTiles(device);
            if (effects is not null)
            {
                left.Children.Add(effects);
                PageLayout.RegisterSection("lighting", "Effects", effects);
                _stripSettings = new ContentControl { HorizontalContentAlignment = HorizontalAlignment.Stretch, IsTabStop = false };
                left.Children.Add(_stripSettings);
            }
        }
        foreach (var section in plan.Sections.Where(s => s.Kind is not (DeviceSectionKind.Lighting or DeviceSectionKind.Battery)))
        {
            foreach (var built in PropertySections.Build(section, device.Id, _kind, _sectionBindings))
            {
                left.Children.Add(built.Element);
                PageLayout.RegisterSection(built.Key, built.Title, built.Element);
            }
        }

        var side = BuildDeviceSide(device, moreLighting: null);
        Sections.Children.Add(SideBySide(left, side));
        UpdateSidePanel();
    }

    /// <summary>The strip, then lights, what it plays and brightness in big words (on and off is the lights switch beside).</summary>
    private FrameworkElement BuildStripStage(DeviceItem device)
    {
        _stripView = new StripView();
        var lights = device.Zones.Sum(z => Math.Max(0, z.LedCount));

        var (lightsBlock, lightsValue, lightsNote) = Fact("LIGHTS");
        lightsValue.Text = lights.ToString(CultureInfo.CurrentCulture);
        lightsNote.Text = device.Zones.Count > 1 ? $"In {device.Zones.Count} parts" : "On one strip";
        AutomationProperties.SetName(lightsBlock, $"{lights} lights");
        var (playingBlock, playing, playingNote) = Fact("PLAYING");
        var (brightBlock, bright, _) = Fact("BRIGHTNESS");
        _stripPlaying = playing;
        _stripPlayingNote = playingNote;
        _stripBrightness = bright;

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
        UpdateStripFacts();
        return stage;
    }

    /// <summary>
    /// One tile per effect the strip can play (Orlum's effects when it takes colours from the PC, then its own built-in
    /// effects). Null when there is nothing to choose.
    /// </summary>
    private FrameworkElement? BuildEffectTiles(DeviceItem device)
    {
        var tiles = new List<Button>();
        var orderedIds = new[] { EffectPreview.StaticId, EffectPreview.BreathingId, EffectPreview.RainbowWaveId, EffectPreview.SpectrumCycleId, EffectPreview.GradientId };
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
                var words = StripEffectWords(e.Id);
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
            var label = new TextBlock { Text = "Built into the strip", Style = S("LsCaptionTextStyle"), VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(0, 0, 6, 0) };
            ThemeBrushes.Bind(label, TextBlock.ForegroundProperty, "LsTextSecondaryBrush");
            row.Children.Add(label);
            foreach (var mode in modes)
            {
                var name = ParamEditor.FormatOptionLabel(mode);
                var chip = new Button { Content = name, Padding = new Thickness(12, 4, 12, 5), CornerRadius = new CornerRadius(14), MinHeight = 0, Tag = "chip" };
                AutomationProperties.SetName(chip, $"{name}, built into the strip");
                ToolTipService.SetToolTip(chip, "Runs on the strip by itself, also when the PC is off");
                chip.Click += (_, _) => PlayTile("mode:" + mode, name);
                _stripTiles.Add((chip, "mode:" + mode));
                row.Children.Add(chip);
            }
            builtIn = new ScrollViewer { Content = row, HorizontalScrollBarVisibility = ScrollBarVisibility.Auto, VerticalScrollBarVisibility = ScrollBarVisibility.Disabled, HorizontalScrollMode = ScrollMode.Auto, VerticalScrollMode = ScrollMode.Disabled };
        }
        if (tiles.Count == 0)
        {
            return null;
        }

        var grid = new Grid { ColumnSpacing = 10, RowSpacing = 10, Margin = new Thickness(0, 14, 0, 0) };
        void Lay(double width)
        {
            var cols = width >= 600 ? 3 : width >= 360 ? 2 : 1;
            grid.ColumnDefinitions.Clear();
            grid.RowDefinitions.Clear();
            for (var c = 0; c < cols; c++)
            {
                grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            }
            for (var r = 0; r < (tiles.Count + cols - 1) / cols; r++)
            {
                grid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            }
            for (var i = 0; i < tiles.Count; i++)
            {
                Grid.SetColumn(tiles[i], i % cols);
                Grid.SetRow(tiles[i], i / cols);
            }
        }
        foreach (var t in tiles)
        {
            grid.Children.Add(t);
        }
        grid.SizeChanged += (_, e) =>
        {
            if (Math.Abs(e.NewSize.Width - e.PreviousSize.Width) > 0.5)
            {
                Lay(e.NewSize.Width);
            }
        };
        Lay(700);

        var title = new TextBlock { Text = "Effects", Style = S("LsBodyStrongTextStyle") };
        AutomationProperties.SetHeadingLevel(title, Microsoft.UI.Xaml.Automation.Peers.AutomationHeadingLevel.Level2);
        var caption = new TextBlock { Text = "Choose one and the strip plays it at once.", Style = S("LsCaptionTextStyle"), TextWrapping = TextWrapping.Wrap, Margin = new Thickness(0, 2, 0, 0) };
        ThemeBrushes.Bind(caption, TextBlock.ForegroundProperty, "LsTextSecondaryBrush");
        var panel = new StackPanel();
        panel.Children.Add(title);
        panel.Children.Add(caption);
        panel.Children.Add(grid);
        if (builtIn is not null)
        {
            panel.Children.Add(builtIn);
        }
        var card = Surface(panel, new Thickness(20, 16, 20, 20));
        AutomationProperties.SetName(card, "Effects");
        return card;
    }

    /// <param name="key">Effect id, <see cref="SolidTile"/> or <c>mode:&lt;name&gt;</c>.</param>
    /// <param name="previewId">Effect drawn in the tile's preview; null for built-in effects (no preview).</param>
    private Button EffectTile(string key, string name, string caption, string? previewId)
    {
        var content = new StackPanel { Spacing = 1 };
        if (previewId is not null)
        {
            var preview = new LedStripPreview { Height = 18, Margin = new Thickness(0, 0, 0, 9) };
            AutomationProperties.SetAccessibilityView(preview, Microsoft.UI.Xaml.Automation.Peers.AccessibilityView.Raw);
            preview.SetColors(TilePreview(previewId));
            content.Children.Add(preview);
        }
        else
        {
            var icon = new FontIcon { Glyph = Glyphs.Lighting, FontSize = 16, HorizontalAlignment = HorizontalAlignment.Left, Margin = new Thickness(0, 0, 0, 9) };
            ThemeBrushes.Bind(icon, FontIcon.ForegroundProperty, "LsTextSecondaryBrush");
            content.Children.Add(icon);
        }
        content.Children.Add(new TextBlock { Text = name, Style = S("LsBodyStrongTextStyle"), TextTrimming = TextTrimming.CharacterEllipsis });
        var cap = new TextBlock { Text = caption, Style = S("LsCaptionTextStyle"), TextTrimming = TextTrimming.CharacterEllipsis };
        ThemeBrushes.Bind(cap, TextBlock.ForegroundProperty, "LsTextSecondaryBrush");
        content.Children.Add(cap);

        var tile = new Button
        {
            Content = content,
            Padding = new Thickness(12, 12, 12, 10),
            HorizontalAlignment = HorizontalAlignment.Stretch,
            HorizontalContentAlignment = HorizontalAlignment.Stretch,
            VerticalAlignment = VerticalAlignment.Stretch,
            VerticalContentAlignment = VerticalAlignment.Top,
            CornerRadius = new CornerRadius(8),
            Tag = key,
        };
        AutomationProperties.SetName(tile, name);
        AutomationProperties.SetHelpText(tile, caption);
        tile.Click += (_, _) => PlayTile(key, name);
        _stripTiles.Add((tile, key));
        return tile;
    }

    /// <summary>A still frame of the effect with its default settings, on 24 lights.</summary>
    internal static List<Windows.UI.Color> TilePreview(string effectId)
    {
        var positions = EffectPreview.BuildLinearLayout(24);
        IReadOnlyDictionary<string, JsonElement>? p = effectId switch
        {
            SolidTile or EffectPreview.StaticId => Params(("color", "#1f5bff")),
            EffectPreview.BreathingId => Params(("color", "#1f5bff"), ("period_s", 4.0)),
            EffectPreview.SpectrumCycleId => Params(("period_s", 10.0)),
            EffectPreview.GradientId => Params(("colors", DefaultGradientColours)),
            _ => null,
        };
        // Breathing at mid-fade, the colour cycle on purple: frames that say what the effect does.
        var t = effectId switch { EffectPreview.BreathingId => 1.3, EffectPreview.SpectrumCycleId => 7.6, _ => 0.0 };
        var id = effectId == SolidTile ? EffectPreview.StaticId : effectId;
        return EffectPreview.RenderEffect(id, p, positions, t).Select(c => Windows.UI.Color.FromArgb(255, c.R, c.G, c.B)).ToList();
    }

    private static readonly string[] DefaultGradientColours = ["#1f5bff", "#ff7a00"];

    private static Dictionary<string, JsonElement> Params(params (string Key, object Value)[] values) =>
        values.ToDictionary(v => v.Key, v => JsonSerializer.SerializeToElement(v.Value), StringComparer.Ordinal);

    // ------------------------------------------------------------------ playing

    /// <summary>The tile key the device's look matches, or null (off, several colours, set by another app).</summary>
    private string? CurrentStripTile() => _device?.Source switch
    {
        StaticSource s when s.Colors.Count > 0 && s.Colors.Distinct(StringComparer.OrdinalIgnoreCase).Count() == 1 && !IsBlackHex(s.Colors[0]) => SolidTile,
        EffectSource e => e.EffectId,
        HardwareModeSource h => "mode:" + h.ModeName,
        _ => null,
    };

    private static bool IsBlackHex(string hex) =>
        ColorUtil.TryParseHex(hex, out var r, out var g, out var b) && r == 0 && g == 0 && b == 0;

    private float StripBrightness => _device is null || _device.Source is null or OffSource || _device.Brightness <= 0 ? 1f : _device.Brightness;

    /// <summary>The colour the strip shows now (solid or the effect's colour), for the next effect that takes one.</summary>
    private string StripColour()
    {
        return _device?.Source switch
        {
            StaticSource { Colors.Count: > 0 } s when !IsBlackHex(s.Colors[0]) => s.Colors[0],
            EffectSource e when e.Params.TryGetValue("color", out var c) && c.ValueKind == JsonValueKind.String => c.GetString()!,
            EffectSource e when e.Params.TryGetValue("colors", out var cs) && cs.ValueKind == JsonValueKind.Array && cs.GetArrayLength() > 0 => cs[0].GetString()!,
            _ => "#1f5bff",
        };
    }

    private void PlayTile(string key, string name)
    {
        if (_device is not { } device)
        {
            return;
        }
        var id = device.Id;
        var brightness = StripBrightness;
        if (key.StartsWith("mode:", StringComparison.Ordinal))
        {
            var mode = key[5..];
            Run(async ct => await App.Connection.RequireClient().SetModeAsync(id, mode, ct: ct), name).SafeFireAndForget("Strip lighting");
        }
        else if (key == SolidTile)
        {
            var colour = StripColour();
            Run(async ct => await App.Connection.RequireClient().SetColorAsync(id, colour, brightness, wait: false, ct: ct), name).SafeFireAndForget("Strip lighting");
        }
        else
        {
            var p = DefaultStripParams(key);
            Run(async ct => await App.Connection.RequireClient().SetEffectAsync(id, key, p, brightness, wait: false, ct: ct), name).SafeFireAndForget("Strip lighting");
        }
        App.Shell.Announce($"Strip lights: {name}");
    }

    /// <summary>Settings for an effect just chosen: the current ones if it is already playing, else its defaults with the strip's colour.</summary>
    private Dictionary<string, object?> DefaultStripParams(string effectId)
    {
        if (_device?.Source is EffectSource e && e.EffectId == effectId)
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

    private async Task Run(Func<CancellationToken, Task<MutationResult>> call, string what)
    {
        _stripThrottle?.CancelPending();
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
    private void SetStripParam(string key, object value, string what)
    {
        if (_device is not { Source: EffectSource e } device || _stripThrottle is null)
        {
            return;
        }
        var p = e.Params.ToDictionary(kv => kv.Key, kv => (object?)kv.Value, StringComparer.Ordinal);
        p[key] = value;
        var id = device.Id;
        var effect = e.EffectId;
        var brightness = StripBrightness;
        _stripThrottle.Post(async ct =>
        {
            var r = await App.Connection.RequireClient().SetEffectAsync(id, effect, p, brightness, wait: false, ct: ct);
            App.Shell.ReportMutation(r, what);
        });
    }

    // ------------------------------------------------------------------ the chosen effect's settings

    /// <summary>Speeds offered (slow, medium, fast) as the effect's own setting: seconds per cycle, or cycles per second.</summary>
    private static (string Key, double[] Values, string[] Labels)? SpeedSetting(string effectId) => effectId switch
    {
        EffectPreview.BreathingId => ("period_s", [6, 4, 2], ["Slow", "Medium", "Fast"]),
        EffectPreview.RainbowWaveId => ("period_s", [10, 5, 2.5], ["Slow", "Medium", "Fast"]),
        EffectPreview.SpectrumCycleId => ("period_s", [20, 10, 4], ["Slow", "Medium", "Fast"]),
        EffectPreview.GradientId => ("speed", [0, 0.1, 0.3], ["Still", "Slow", "Fast"]),
        _ => null,
    };

    private static double? ParamNumber(EffectSource e, string key) =>
        e.Params.TryGetValue(key, out var v) && v.ValueKind == JsonValueKind.Number ? v.GetDouble() : null;

    private static int NearestIndex(double[] values, double value)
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
    private void UpdateStripSettings()
    {
        if (_stripSettings is null || _device is null)
        {
            return;
        }
        var key = CurrentStripTile();
        if (key != _stripSettingsFor)
        {
            _stripSettingsFor = key;
            _stripSettingSync.Clear();
            _stripSettings.Content = BuildStripSettings(key);
        }
        _stripUpdating = true;
        foreach (var sync in _stripSettingSync)
        {
            sync();
        }
        _stripUpdating = false;
    }

    private FrameworkElement? BuildStripSettings(string? key)
    {
        if (key is null || key.StartsWith("mode:", StringComparison.Ordinal))
        {
            return null;
        }
        var group = new SettingsGroup();
        var name = StripEffectName(key == SolidTile ? EffectPreview.StaticId : key);
        AutomationProperties.SetName(group, $"{name} settings");

        if (key == SolidTile)
        {
            group.Items.Add(new SettingsRow { Header = "Colour", Content = StripSwatches(() => StripColour(), (hex, colourName) =>
            {
                if (_device is { } d && _stripThrottle is not null)
                {
                    var id = d.Id;
                    var brightness = StripBrightness;
                    _stripThrottle.Post(async ct =>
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
                group.Items.Add(new SettingsRow { Header = "Colour", Content = StripSwatches(() => StripColour(), (hex, _) => SetStripParam("color", hex, "Colour")) });
            }
            if (key == EffectPreview.GradientId)
            {
                for (var i = 0; i < 2; i++)
                {
                    var at = i;
                    string Current() => _device?.Source is EffectSource { } e && e.Params.TryGetValue("colors", out var cs)
                        && cs.ValueKind == JsonValueKind.Array && cs.GetArrayLength() > at ? cs[at].GetString() ?? "" : "";
                    group.Items.Add(new SettingsRow
                    {
                        Header = at == 0 ? "From" : "To",
                        Description = at == 0 ? "The colour at light 1" : "The colour at the far end",
                        Content = StripSwatches(Current, (hex, _) =>
                        {
                            if (_device?.Source is not EffectSource e || !e.Params.TryGetValue("colors", out var cs) || cs.ValueKind != JsonValueKind.Array)
                            {
                                return;
                            }
                            var colours = cs.EnumerateArray().Select(c => c.GetString() ?? "#000000").ToArray();
                            if (at < colours.Length)
                            {
                                colours[at] = hex;
                                SetStripParam("colors", colours, "Colours");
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
                    if (!_stripUpdating && seg.SelectedIndex >= 0)
                    {
                        SetStripParam(speed.Key, speed.Values[seg.SelectedIndex], "Speed");
                    }
                };
                _stripSettingSync.Add(() =>
                {
                    if (_device?.Source is EffectSource e)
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
        var label = new TextBlock { Text = name.ToUpperInvariant(), Style = S("LsSmallTextStyle"), FontWeight = Microsoft.UI.Text.FontWeights.SemiBold, Margin = new Thickness(4, 4, 0, 8) };
        ThemeBrushes.Bind(label, TextBlock.ForegroundProperty, "LsTextTertiaryBrush");
        AutomationProperties.SetAccessibilityView(label, Microsoft.UI.Xaml.Automation.Peers.AccessibilityView.Raw);
        var panel = new StackPanel();
        panel.Children.Add(label);
        panel.Children.Add(group);
        return panel;
    }

    /// <summary>Quick colours and "another colour"; the one in use is ringed.</summary>
    private StackPanel StripSwatches(Func<string> current, Action<string, string> pick)
    {
        var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6 };
        foreach (var (name, hex) in MouseColours)
        {
            row.Children.Add(Swatch(name, hex, () => pick(hex, name.ToLowerInvariant())));
        }
        row.Children.Add(CustomColourButton((hex, name) => pick(hex, name), "Use"));
        _stripSettingSync.Add(() =>
        {
            var now = current();
            foreach (var b in row.Children.OfType<Button>().Where(b => b.Tag is string))
            {
                var on = string.Equals((string)b.Tag, now, StringComparison.OrdinalIgnoreCase);
                b.BorderBrush = on ? ThemeBrushes.Resolve(this, "LsTextPrimaryBrush") : new SolidColorBrush(Microsoft.UI.Colors.Transparent);
                AutomationProperties.SetItemStatus(b, on ? "In use" : "");
            }
        });
        return row;
    }

    // ------------------------------------------------------------------ live state

    /// <summary>Facts, the ringed tile and the settings card from the device's current look.</summary>
    private void UpdateStripPanel()
    {
        if (_device is null || _stripPlaying is null)
        {
            return;
        }
        UpdateStripFacts();
        var current = CurrentStripTile();
        foreach (var (tile, key) in _stripTiles)
        {
            var on = key == current;
            var chip = (string?)tile.Tag == "chip";
            tile.BorderThickness = new Thickness(on ? 2 : 1);
            tile.BorderBrush = on ? ThemeBrushes.Resolve(this, "LsAccentBrush") : ThemeBrushes.Resolve(this, "LsCardStrokeBrush");
            tile.Padding = chip ? (on ? new Thickness(11, 3, 11, 4) : new Thickness(12, 4, 12, 5))
                : on ? new Thickness(11, 11, 11, 9) : new Thickness(12, 12, 12, 10);
            AutomationProperties.SetItemStatus(tile, on ? "Playing" : "");
        }
        UpdateStripSettings();
    }

    private void UpdateStripFacts()
    {
        if (_device is not { } device || _stripPlaying is null || _stripPlayingNote is null || _stripBrightness is null)
        {
            return;
        }
        var source = device.Source;
        var off = source is OffSource || CurrentStripTile() is null && source is StaticSource s && s.Colors.All(IsBlackHex);
        (_stripPlaying.Text, _stripPlayingNote.Text) = source switch
        {
            null => ("Not set", "Not set by Orlum"),
            _ when off => ("Off", "The lights are off"),
            StaticSource st when CurrentStripTile() == SolidTile => ("Solid", ColorNames.Describe(st.Colors[0])),
            StaticSource => ("Your colours", "Several colours"),
            EffectSource e => (StripEffectName(e.EffectId), StripEffectNote(e)),
            HardwareModeSource h => (ParamEditor.FormatOptionLabel(h.ModeName), "Built-in effect"),
            _ => (DevicePreview.Describe(source, App.Store.Effects), ""),
        };
        _stripBrightness.Text = off ? "—" : string.Create(CultureInfo.CurrentCulture, $"{Math.Round(device.Brightness * 100)}%");
        if (_stripPlaying.Parent is FrameworkElement block)
        {
            AutomationProperties.SetName(block, $"Playing {_stripPlaying.Text}, {_stripPlayingNote.Text}");
        }
    }

    private static string StripEffectNote(EffectSource e)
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

    private void RenderStripPreview(double t)
    {
        if (_stripView is null || _device is null)
        {
            return;
        }
        // Lights stay visible at low brightness: the strip shows the colour, the facts say how bright it is.
        var lit = _device.Source is not OffSource;
        var shown = lit ? 0.45f + 0.55f * Math.Clamp(_device.Brightness, 0f, 1f) : 0f;
        var frame = DevicePreview.ZoneColors(_device.Zones, _device.Source, shown, t);
        var colours = new List<Windows.UI.Color>();
        foreach (var z in _device.Zones)
        {
            if (frame.TryGetValue(z.Name, out var c))
            {
                colours.AddRange(c);
            }
        }
        _stripView.SetColors(colours);
        var text = DevicePreview.PreviewText(colours.Count, _device.Source, App.Store.Effects);
        if (_stripView.Description != text)
        {
            _stripView.Description = text;
        }
    }
}
