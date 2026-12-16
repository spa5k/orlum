// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.ComponentModel;
using System.Diagnostics;
using System.Text.Json;
using Orlum.App.Controls;
using Orlum.App.Services;
using Orlum.Client;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace Orlum.App.Views.Sections;

/// <summary>What a <see cref="LightingEditor"/> edits and how it words it.</summary>
public sealed class LightingEditorOptions
{
    /// <summary>Lower-case noun for sentences: "keyboard", "memory", "lights".</summary>
    public required string Noun { get; init; }

    /// <summary>Friendly zone names by the service's zone name.</summary>
    public IReadOnlyDictionary<string, string>? ZoneNames { get; init; }

    /// <summary>One more choice in the effect list that the page itself handles ("Paint each key").</summary>
    public LightingChoice? Custom { get; init; }

    /// <summary>What the Lights switch does; by default each device's lights go off and come back as they were.</summary>
    public Func<bool, Task>? SetOn { get; init; }

    /// <summary>
    /// Change only the brightness of a look with several colours in one zone. Without it the slider is off for such a
    /// look, because the service sets brightness together with one colour per zone.
    /// </summary>
    public Func<float, CancellationToken, Task>? SetBrightness { get; init; }

    /// <summary>Leave out the Lights switch (the page has its own).</summary>
    public bool HideSwitch { get; init; }

    /// <summary>Leave out "Apply to" under a solid colour (the page gives each part its own colour).</summary>
    public bool HideZoneChoice { get; init; }

    /// <summary>What the Effect card says while the devices show different looks; a sentence about devices by default.</summary>
    public string? MixedLooks { get; init; }
}

/// <summary>A choice a page adds to the effect list.</summary>
/// <param name="Name">"Paint each key".</param>
/// <param name="Caption">What it does, shown under "Effect".</param>
/// <param name="IsCurrent">True while the device shows this look.</param>
/// <param name="Choose">The user picked it.</param>
/// <param name="Rows">Rows shown in the expander while it is current; none when null.</param>
/// <param name="Leave">The user picked another entry of the list.</param>
public sealed record LightingChoice(string Name, string Caption, Func<bool> IsCurrent, Action Choose, Func<IReadOnlyList<FrameworkElement>>? Rows = null, Action? Leave = null);

/// <summary>
/// The lighting settings of one device, or of several at once, the way Windows' Dynamic Lighting page has them: a
/// Lights switch, Brightness, and an Effect expander whose list has the app's effects and the device's own together.
/// Choosing anything shows on the lights at once; the rows in the expander are the chosen effect's settings in plain
/// words (<see cref="EffectWords"/>). It follows changes made elsewhere (profiles, the command line, another page).
/// Colours, speeds and brightness go through the latest-wins throttle.
/// </summary>
public sealed class LightingEditor : IDisposable
{
    private const string EffectPrefix = "effect:";
    private const string ModePrefix = "mode:";
    private const string CustomKey = "custom";
    private static readonly TimeSpan EchoGuard = TimeSpan.FromMilliseconds(600);

    private readonly IReadOnlyList<DeviceItem> _devices;
    private readonly string _selector;
    private readonly LightingEditorOptions _options;
    private readonly LatestWinsThrottle<Func<CancellationToken, Task>> _throttle;
    private readonly ToggleSwitch _lights = new() { OnContent = "On", OffContent = "Off", MinWidth = 0 };
    private readonly Slider _brightness;
    private readonly TextBlock _brightnessText;
    private readonly SettingsRow _brightnessRow;
    private readonly ComboBox _effects = new() { MinWidth = 200 };
    private readonly SettingsExpanderRow _effectRow;
    private readonly List<Action> _sync = [];
    private string? _zone;
    private string? _rowsFor = "";
    private string _listSignature = "";
    private long _lastInput;

    // A look just chosen, until the devices show it: later changes (a speed, the brightness) build on it, not on the
    // look the devices still report.
    private static readonly TimeSpan PendingFor = TimeSpan.FromSeconds(3);
    private string? _pendingKey;
    private Dictionary<string, object?>? _pendingParams;
    private string? _pendingColour;
    private long _pendingAt;
    private bool _updating;
    private bool _switching;

    /// <param name="devices">The devices, all with lights; the first lit one is what the controls show.</param>
    /// <param name="selector">The service's selector for exactly these devices (<c>all</c>, an id, or ids with commas).</param>
    /// <param name="options">Wording and page-specific choices.</param>
    public LightingEditor(IReadOnlyList<DeviceItem> devices, string selector, LightingEditorOptions options)
    {
        _devices = devices;
        _selector = selector;
        _options = options;
        _throttle = UiThrottle.ReportLightsErrors(Microsoft.UI.Dispatching.DispatcherQueue.GetForCurrentThread());

        Group = new SettingsGroup();
        AutomationProperties.SetName(Group, "Lighting");

        _lights.Toggled += OnLightsToggled;
        if (!options.HideSwitch)
        {
            Group.Items.Add(new SettingsRow { Header = "Lights", Glyph = Glyphs.Power, Content = _lights });
        }

        (var brightness, _brightness, _brightnessText) = UiFactory.ValueSlider("Brightness", 1, 100, 1);
        _brightness.ValueChanged += OnBrightnessChanged;
        _brightnessRow = new SettingsRow { Header = "Brightness", Glyph = "", Content = brightness };
        Group.Items.Add(_brightnessRow);

        _effects.SelectionChanged += OnEffectPicked;
        _effectRow = new SettingsExpanderRow { Header = "Effect", Glyph = Glyphs.Profiles, Content = _effects };
        Group.Items.Add(_effectRow);

        foreach (var d in _devices)
        {
            d.PropertyChanged += OnDeviceChanged;
        }
        App.Store.Refreshed += OnStoreRefreshed;
        Sync();
    }

    /// <summary>One device's editor.</summary>
    public static LightingEditor ForDevice(DeviceItem device, IReadOnlyDictionary<string, string>? zoneNames = null, LightingChoice? custom = null) =>
        new([device], device.Id, new LightingEditorOptions
        {
            Noun = NavigationModel.KindNoun(device.Kind),
            ZoneNames = zoneNames,
            Custom = custom,
        });

    /// <summary>The cards: Lights, Brightness, Effect. A page can add its own after them.</summary>
    public SettingsGroup Group { get; }

    /// <summary>The cards under a "Lighting" heading, as one section of a device's page.</summary>
    public FrameworkElement Section()
    {
        var panel = new StackPanel();
        panel.Children.Add(new SectionHeader { Title = "Lighting" });
        panel.Children.Add(Group);
        return panel;
    }

    /// <summary>The device whose look the controls show: the first lit one, else the first.</summary>
    private DeviceItem Shown => _devices.FirstOrDefault(IsLit) ?? _devices[0];

    private static bool IsLit(DeviceItem d) => d.Source is not OffSource && (d.Source is not StaticSource s || s.Colors.Any(c => !IsBlack(c)));

    private static bool IsBlack(string hex) => ColorUtil.TryParseHex(hex, out var r, out var g, out var b) && r == 0 && g == 0 && b == 0;

    private static bool IsOneColour(IReadOnlyList<string> colours) => colours.Distinct(StringComparer.OrdinalIgnoreCase).Count() == 1;

    /// <summary>The brightness to send with a look: the slider's while it can be used (it may be ahead of the devices).</summary>
    private float Brightness => _brightness.IsEnabled ? (float)Math.Clamp(_brightness.Value / 100, 0.01, 1)
        : Shown.Brightness is > 0 and var b ? b : 1f;

    private bool Pending => _pendingKey is not null && Stopwatch.GetElapsedTime(_pendingAt) < PendingFor;

    // ------------------------------------------------------------------ following the devices

    private void OnDeviceChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName is nameof(DeviceItem.Source) or nameof(DeviceItem.Brightness) or nameof(DeviceItem.Summary))
        {
            Sync();
        }
    }

    private void OnStoreRefreshed(object? sender, EventArgs e) => Sync();

    /// <summary>Bring every control up to date with what the devices show.</summary>
    public void Sync()
    {
        _updating = true;
        try
        {
            var shown = Shown;
            var on = _devices.Any(IsLit);
            if (!_switching)
            {
                _lights.IsOn = on;
            }

            ShowValue(_brightness, Math.Max(1, Math.Round(shown.Brightness * 100)));
            _brightnessText.Text = $"{_brightness.Value:0}%";
            var canDim = on && CanDim(shown);
            _brightness.IsEnabled = canDim;
            var levels = _devices.Where(IsLit).Select(d => Math.Round(d.Brightness * 100)).Distinct().Count();
            _brightnessRow.Description = !on || canDim ? levels > 1 ? "Different on each device" : null!
                : shown.Source is null or ExternalSource ? "Choose an effect first"
                : $"The {_options.Noun} sets this itself for this look";

            RebuildList();
            var key = CurrentKey();
            SelectKey(key);
            _effectRow.Description = Caption(key, shown);
            if (key != _rowsFor)
            {
                _rowsFor = key;
                _sync.Clear();
                // A new list: the expander doesn't follow changes inside the one it has.
                var rows = Rows(key);
                _effectRow.Items = rows;
                // Nothing to show inside (off, different looks, an effect built into the device): keep it closed.
                _effectRow.IsExpanded = rows.Count > 0;
            }
            foreach (var sync in _sync)
            {
                sync();
            }
        }
        finally
        {
            _updating = false;
        }
    }

    /// <summary>The list entry the devices show, or null (off, not set, different looks).</summary>
    private string? CurrentKey()
    {
        if (_options.Custom?.IsCurrent() == true)
        {
            return CustomKey;
        }
        var keys = _devices.Where(IsLit).Select(d => KeyOf(d.Source)).Distinct().ToList();
        if (Pending)
        {
            if (keys.Count != 1 || keys[0] != _pendingKey)
            {
                return _pendingKey;
            }
            _pendingKey = null;
        }
        return keys.Count == 1 ? keys[0] : null;
    }

    private static string? KeyOf(Source? source) => source switch
    {
        StaticSource => EffectPrefix + EffectPreview.StaticId,
        EffectSource e => EffectPrefix + e.EffectId,
        HardwareModeSource h => ModePrefix + h.ModeName,
        _ => null,
    };

    private string Caption(string? key, DeviceItem shown)
    {
        if (key == CustomKey)
        {
            return _options.Custom!.Caption;
        }
        if (key is null)
        {
            var looks = _devices.Where(IsLit).Select(d => KeyOf(d.Source)).Distinct().Count();
            return looks == 0 ? "The lights are off"
                : looks > 1 ? _options.MixedLooks ?? "Different looks. Choose one to use it on every device."
                : shown.Source is ExternalSource ? "Another app set these lights"
                : "Orlum hasn't set these lights yet";
        }
        if (key.StartsWith(ModePrefix, StringComparison.Ordinal))
        {
            return $"Runs on the {_options.Noun} by itself, also without Orlum";
        }
        var id = key[EffectPrefix.Length..];
        if (id == EffectPreview.StaticId && shown.Source is StaticSource s && !IsOneColour(s.Colors))
        {
            return "Several colours";
        }
        return EffectWords.For(id)?.Caption ?? App.Store.Effects.FirstOrDefault(e => e.Id == id)?.Description ?? "";
    }

    // ------------------------------------------------------------------ the effect list

    /// <summary>Fill the list when the effects or the devices' own modes changed (never while it is open: that crashes XAML).</summary>
    private void RebuildList()
    {
        var direct = _devices.Any(d => d.Summary.Caps.Direct);
        List<EffectInfo> effects = direct ? [.. EffectWords.Sorted(App.Store.Effects)] : [];
        var modes = _devices.Select(d => d.Modes.Where(m => !string.Equals(m, "Direct", StringComparison.OrdinalIgnoreCase)))
            .Aggregate((a, b) => a.Intersect(b, StringComparer.Ordinal)).ToList();
        var signature = string.Join("|", effects.Select(e => e.Id).Append("//").Concat(modes));
        if (signature == _listSignature || _effects.IsDropDownOpen)
        {
            return;
        }
        _listSignature = signature;
        _effects.Items.Clear();
        if (_options.Custom is { } custom)
        {
            _effects.Items.Add(Choice(custom.Name, CustomKey));
        }
        if (direct && effects.All(e => e.Id != EffectPreview.StaticId))
        {
            _effects.Items.Add(Choice(EffectWords.Name(EffectPreview.StaticId, null), EffectPrefix + EffectPreview.StaticId));
        }
        string? group = null;
        foreach (var e in effects)
        {
            if (EffectWords.Group(e.Id) is var g && g != group)
            {
                group = g;
                _effects.Items.Add(Heading(g ?? "More"));
            }
            _effects.Items.Add(Choice(EffectWords.Name(e.Id, App.Store.Effects), EffectPrefix + e.Id));
        }
        if (modes.Count == 0)
        {
            return;
        }
        var builtIn = $"Built into the {_options.Noun}";
        if (_effects.Items.Count > 0)
        {
            _effects.Items.Add(Heading(builtIn));
        }
        foreach (var m in modes)
        {
            var item = Choice(EffectWords.Readable(m), ModePrefix + m);
            AutomationProperties.SetName(item, $"{EffectWords.Readable(m)}, built into the {_options.Noun}");
            _effects.Items.Add(item);
        }
    }

    /// <summary>A title between the entries of the list, which can't be chosen.</summary>
    private static ComboBoxItem Heading(string title)
    {
        var heading = new ComboBoxItem { Content = new TextBlock { Text = title, Style = UiFactory.S(Res.TextStyle.Caption) }, IsEnabled = false };
        AutomationProperties.SetName(heading, title);
        return heading;
    }

    private static ComboBoxItem Choice(string name, string key) => new() { Content = name, Tag = key };

    private void SelectKey(string? key)
    {
        var item = key is null ? null : _effects.Items.OfType<ComboBoxItem>().FirstOrDefault(i => (string?)i.Tag == key);
        _effects.PlaceholderText = !_devices.Any(IsLit) ? "Off"
            : _devices.Where(IsLit).Select(d => KeyOf(d.Source)).Distinct().Count() > 1 ? "Different looks"
            : "Choose an effect";
        if (!ReferenceEquals(_effects.SelectedItem, item))
        {
            _effects.SelectedItem = item;
        }
    }

    private void OnEffectPicked(object sender, SelectionChangedEventArgs e)
    {
        if (_updating || _effects.SelectedItem is not ComboBoxItem { Tag: string key, Content: string name })
        {
            return;
        }
        if (key == CustomKey)
        {
            _throttle.CancelPending();
            _pendingKey = null;
            _options.Custom!.Choose();
            Sync();
            return;
        }
        _options.Custom?.Leave?.Invoke();
        var brightness = Brightness;
        _pendingKey = key;
        _pendingAt = Stopwatch.GetTimestamp();
        _pendingParams = null;
        _pendingColour = null;
        if (key.StartsWith(ModePrefix, StringComparison.Ordinal))
        {
            var mode = key[ModePrefix.Length..];
            Run(name, client => client.SetModeAsync(_selector, mode));
            return;
        }
        var id = key[EffectPrefix.Length..];
        var colour = ShownColour();
        if (id == EffectPreview.StaticId)
        {
            _pendingColour = colour;
            Run(name, client => client.SetColorAsync(_selector, colour, brightness));
            return;
        }
        var parameters = StartParams(id, colour);
        _pendingParams = parameters;
        Run(name, client => client.SetEffectAsync(_selector, id, parameters, brightness));
    }

    /// <summary>
    /// Settings for an effect just chosen: its defaults, in the colour the lights have now unless it has colours of its
    /// own (a fire starts red and orange).
    /// </summary>
    private static Dictionary<string, object?> StartParams(string id, string colour)
    {
        var p = new Dictionary<string, object?>(StringComparer.Ordinal);
        if (EffectWords.HasOwnColours(id))
        {
            return p;
        }
        foreach (var spec in App.Store.Effects.FirstOrDefault(e => e.Id == id)?.Params ?? [])
        {
            switch (spec.Type)
            {
                case ParamTypes.Color when spec.Key == "color":
                    p[spec.Key] = colour;
                    break;
                case ParamTypes.ColorList:
                    p[spec.Key] = new[] { colour, string.Equals(colour, "#1f5bff", StringComparison.OrdinalIgnoreCase) ? "#ff3fa4" : "#1f5bff" };
                    break;
            }
        }
        return p;
    }

    /// <summary>The colour the lights have now, for the next effect that takes one.</summary>
    private string ShownColour() => Shown.Source switch
    {
        StaticSource s when s.Colors.FirstOrDefault(c => !IsBlack(c)) is { } c => c,
        EffectSource e when Text(e, "color") is { } c => c,
        EffectSource e when Colours(e, "colors") is [var c, ..] => c,
        HardwareModeSource { Params.Colors: [var c, ..] } => c,
        _ => "#fff1dc",
    };

    // ------------------------------------------------------------------ the chosen effect's settings

    private List<object> Rows(string? key)
    {
        var rows = new List<object>();
        if (key is null || key.StartsWith(ModePrefix, StringComparison.Ordinal))
        {
            return rows;
        }
        if (key == CustomKey)
        {
            rows.AddRange(_options.Custom!.Rows?.Invoke() ?? []);
            return rows;
        }
        var id = key[EffectPrefix.Length..];
        if (id == EffectPreview.StaticId)
        {
            if (!_options.HideZoneChoice && _devices is [{ Zones.Count: > 1 } device])
            {
                rows.Add(ZoneRow(device));
            }
            rows.Add(SolidColourRow());
            return rows;
        }
        foreach (var spec in App.Store.Effects.FirstOrDefault(e => e.Id == id)?.Params ?? [])
        {
            if (ParamRow(spec) is { } row)
            {
                rows.Add(row);
            }
        }
        return rows;
    }

    /// <summary>"Apply to": the whole device or one part. Only solid colours can go to one part.</summary>
    private SettingsRow ZoneRow(DeviceItem device)
    {
        var box = new ComboBox { MinWidth = 200 };
        box.Items.Add(new ComboBoxItem { Content = $"Whole {_options.Noun}" });
        foreach (var z in device.Zones)
        {
            box.Items.Add(new ComboBoxItem { Content = _options.ZoneNames?.GetValueOrDefault(z.Name) ?? z.Name, Tag = z.Name });
        }
        box.SelectedIndex = Math.Max(0, box.Items.OfType<ComboBoxItem>().ToList().FindIndex(i => (string?)i.Tag == _zone));
        box.SelectionChanged += (_, _) =>
        {
            _zone = (box.SelectedItem as ComboBoxItem)?.Tag as string;
            Sync();
        };
        return new SettingsRow { Header = "Apply to", Content = box };
    }

    private SettingsRow SolidColourRow()
    {
        var swatches = new ColourSwatches();
        swatches.Picked += (_, hex) =>
        {
            var brightness = Brightness;
            var selector = _zone is null ? _selector : $"zone:{_devices[0].Id}/{_zone}";
            Post("Colour", (client, ct) => client.SetColorAsync(selector, hex, brightness, wait: false, ct: ct));
        };
        _sync.Add(() =>
        {
            var device = Shown;
            var colours = device.Source is StaticSource s
                ? _zone is null ? s.Colors : DevicePreview.StaticZoneColors(device.Zones, s, _zone) ?? []
                : [];
            swatches.Current = IsOneColour(colours) ? colours[0] : null;
        });
        return new SettingsRow { Header = "Colour", Content = swatches };
    }

    private SettingsRow? ParamRow(ParamSpec spec)
    {
        var (title, description) = EffectWords.Setting(spec);
        FrameworkElement? control = spec.Type switch
        {
            ParamTypes.Color => ColourControl(spec, title),
            ParamTypes.ColorList => ColourListControl(spec, title),
            ParamTypes.Number when EffectSpeed.IsSpeed(spec) => SpeedControl(spec, title),
            ParamTypes.Number when spec is { Min: { } min, Max: { } max } && max > min => NumberControl(spec, title, min, max),
            ParamTypes.Enum when spec.Options is { Count: > 1 } options => ChoiceControl(spec, title, options),
            ParamTypes.Bool => SwitchControl(spec, title),
            _ => null,
        };
        return control is null ? null : new SettingsRow { Header = title, Description = description!, Content = control };
    }

    private ColourSwatches ColourControl(ParamSpec spec, string title)
    {
        var swatches = new ColourSwatches();
        swatches.Picked += (_, hex) => SetParam(spec.Key, hex, title);
        _sync.Add(() => swatches.Current = Effect is { } e ? Text(e, spec.Key) ?? Text(spec.Default) : null);
        return swatches;
    }

    private ContentControl ColourListControl(ParamSpec spec, string title)
    {
        var host = new ContentControl { IsTabStop = false };
        var min = Math.Max(1, spec.MinLen ?? 1);
        var max = Math.Max(min, spec.MaxLen ?? 8);
        string[] built = [];

        void Changed(List<string> colours, bool rebuild)
        {
            built = [.. colours];
            if (rebuild)
            {
                host.Content = ColourList(colours, min, max, title, Changed);
            }
            SetParam(spec.Key, built, title);
        }

        _sync.Add(() =>
        {
            var colours = (Effect is { } e ? Colours(e, spec.Key) : null) ?? Colours(spec.Default) ?? [];
            if (host.Content is not null && colours.SequenceEqual(built, StringComparer.OrdinalIgnoreCase))
            {
                return;
            }
            built = [.. colours];
            host.Content = ColourList([.. colours], min, max, title, Changed);
        });
        return host;
    }

    /// <summary>
    /// The colours of an effect that uses several, each a round button that opens a colour picker (with "Remove this
    /// colour" while more than <paramref name="min"/> are left), and "Add a colour" up to <paramref name="max"/>.
    /// <paramref name="changed"/> gets the new list and whether the buttons must be made again.
    /// </summary>
    private static StackPanel ColourList(List<string> colours, int min, int max, string title, Action<List<string>, bool> changed)
    {
        var panel = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 4 };
        for (var i = 0; i < colours.Count; i++)
        {
            var at = i;
            var dot = new Microsoft.UI.Xaml.Shapes.Ellipse { Width = 24, Height = 24, StrokeThickness = 1, Fill = new Microsoft.UI.Xaml.Media.SolidColorBrush(UiFactory.Hex(colours[at])) };
            ThemeBrushes.Bind(dot, Microsoft.UI.Xaml.Shapes.Shape.StrokeProperty, Res.Brush.CardStroke);
            var button = new Button
            {
                Content = dot,
                Padding = new Thickness(2),
                CornerRadius = new CornerRadius(16),
                BorderThickness = new Thickness(2),
                Background = new Microsoft.UI.Xaml.Media.SolidColorBrush(Microsoft.UI.Colors.Transparent),
            };
            void Name()
            {
                var words = $"{title} {at + 1}: {ColorNames.Describe(colours[at])}";
                AutomationProperties.SetName(button, words);
                ToolTipService.SetToolTip(button, words);
            }
            Name();

            var picker = new ColorPicker
            {
                IsAlphaEnabled = false,
                IsAlphaSliderVisible = false,
                IsAlphaTextInputVisible = false,
                IsMoreButtonVisible = false,
                IsColorChannelTextInputVisible = false,
                IsHexInputVisible = true,
            };
            var syncing = false;
            picker.ColorChanged += (_, e) =>
            {
                if (syncing)
                {
                    return;
                }
                colours[at] = ColorUtil.ToHex(e.NewColor.R, e.NewColor.G, e.NewColor.B);
                dot.Fill = new Microsoft.UI.Xaml.Media.SolidColorBrush(UiFactory.Hex(colours[at]));
                Name();
                changed(colours, false);
            };
            var content = new StackPanel { Spacing = 8 };
            content.Children.Add(picker);
            var flyout = new Flyout { Content = content };
            flyout.Opening += (_, _) =>
            {
                syncing = true;
                picker.Color = UiFactory.Hex(colours[at]);
                syncing = false;
            };
            if (colours.Count > min)
            {
                var remove = new Button { Content = "Remove this colour", HorizontalAlignment = HorizontalAlignment.Stretch };
                remove.Click += (_, _) =>
                {
                    flyout.Hide();
                    colours.RemoveAt(at);
                    changed(colours, true);
                };
                content.Children.Add(remove);
            }
            button.Flyout = flyout;
            panel.Children.Add(button);
        }
        if (colours.Count < max)
        {
            var add = new Button
            {
                Content = new FontIcon { Glyph = Glyphs.Add, FontSize = 12 },
                Width = 32,
                Height = 32,
                Padding = new Thickness(0),
                CornerRadius = new CornerRadius(16),
            };
            AutomationProperties.SetName(add, "Add a colour");
            ToolTipService.SetToolTip(add, "Add a colour");
            add.Click += (_, _) =>
            {
                var next = QuickColours.Wide.Select(c => c.Hex).FirstOrDefault(h => !colours.Contains(h, StringComparer.OrdinalIgnoreCase)) ?? "#ffffff";
                colours.Add(next);
                changed(colours, true);
            };
            panel.Children.Add(add);
        }
        return panel;
    }

    private StackPanel SpeedControl(ParamSpec spec, string title)
    {
        var (panel, slider, text) = UiFactory.ValueSlider(title, 0, 100, 1);
        text.MinWidth = 72;
        text.Text = EffectSpeed.Describe(spec, 0);
        slider.ValueChanged += (_, e) =>
        {
            text.Text = EffectSpeed.Describe(spec, e.NewValue);
            SetParam(spec.Key, EffectSpeed.ValueAt(spec, e.NewValue), title);
        };
        _sync.Add(() => ShowValue(slider, EffectSpeed.PositionOf(spec, ParamNumber(spec))));
        return panel;
    }

    private StackPanel NumberControl(ParamSpec spec, string title, double min, double max)
    {
        var percent = min >= 0 && max <= 1;
        string Words(double v) => percent ? $"{v * 100:0}%" : spec.Unit is { Length: > 0 } u ? $"{v:0.##} {u}" : $"{v:0.##}";
        var (panel, slider, text) = UiFactory.ValueSlider(title, min, max, spec.Step ?? (max - min) / 100);
        text.Text = Words(slider.Value);
        slider.ValueChanged += (_, e) =>
        {
            text.Text = Words(e.NewValue);
            SetParam(spec.Key, Math.Round(e.NewValue, 3), title);
        };
        _sync.Add(() => ShowValue(slider, ParamNumber(spec)));
        return panel;
    }

    private ComboBox ChoiceControl(ParamSpec spec, string title, IReadOnlyList<string> options)
    {
        var box = new ComboBox { MinWidth = 200 };
        foreach (var o in options)
        {
            box.Items.Add(new ComboBoxItem { Content = EffectWords.Option(o), Tag = o });
        }
        box.SelectionChanged += (_, _) =>
        {
            if (box.SelectedItem is ComboBoxItem { Tag: string value })
            {
                SetParam(spec.Key, value, title);
            }
        };
        _sync.Add(() =>
        {
            var value = (Effect is { } e ? Text(e, spec.Key) : null) ?? Text(spec.Default);
            box.SelectedIndex = options.ToList().IndexOf(value ?? "");
        });
        return box;
    }

    private ToggleSwitch SwitchControl(ParamSpec spec, string title)
    {
        var toggle = new ToggleSwitch { OnContent = "On", OffContent = "Off", MinWidth = 0 };
        toggle.Toggled += (_, _) => SetParam(spec.Key, toggle.IsOn, title);
        _sync.Add(() => toggle.IsOn = (Param(spec.Key) ?? spec.Default).ValueKind == JsonValueKind.True);
        return toggle;
    }

    /// <summary>Follow the device, but not while the user is dragging (its answers arrive late).</summary>
    private void ShowValue(Slider slider, double value)
    {
        if (Stopwatch.GetElapsedTime(_lastInput) > EchoGuard)
        {
            slider.Value = value;
        }
    }

    /// <summary>The effect the devices show, unless another one was just chosen (its settings start from the defaults).</summary>
    private EffectSource? Effect => Shown.Source is EffectSource e && (!Pending || KeyOf(e) == _pendingKey) ? e : null;

    private JsonElement? Param(string key) => Effect is { } e && e.Params.TryGetValue(key, out var v) ? v : null;

    private double ParamNumber(ParamSpec spec) =>
        Param(spec.Key) is { ValueKind: JsonValueKind.Number } v ? v.GetDouble()
            : spec.Default.ValueKind == JsonValueKind.Number ? spec.Default.GetDouble()
            : spec.Min ?? 0;

    private static string? Text(EffectSource e, string key) => e.Params.TryGetValue(key, out var v) ? Text(v) : null;

    private static string? Text(JsonElement v) => v.ValueKind == JsonValueKind.String ? v.GetString() : null;

    private static List<string>? Colours(EffectSource e, string key) => e.Params.TryGetValue(key, out var v) ? Colours(v) : null;

    private static List<string>? Colours(JsonElement v) =>
        v.ValueKind == JsonValueKind.Array ? v.EnumerateArray().Select(Text).OfType<string>().ToList() : null;

    /// <summary>Change one setting of the effect that is playing, keeping the others.</summary>
    private void SetParam(string key, object value, string what)
    {
        if (_updating)
        {
            return;
        }
        Dictionary<string, object?> p;
        string id;
        if (Pending && _pendingParams is { } pending && _pendingKey!.StartsWith(EffectPrefix, StringComparison.Ordinal))
        {
            p = new Dictionary<string, object?>(pending, StringComparer.Ordinal);
            id = _pendingKey[EffectPrefix.Length..];
        }
        else if (Effect is { } e)
        {
            p = e.Params.ToDictionary(kv => kv.Key, kv => (object?)kv.Value, StringComparer.Ordinal);
            id = e.EffectId;
        }
        else
        {
            return;
        }
        p[key] = value;
        if (Pending && _pendingParams is not null)
        {
            _pendingParams = p;
        }
        var brightness = Brightness;
        Post(what, (client, ct) => client.SetEffectAsync(_selector, id, p, brightness, wait: false, ct: ct));
    }

    // ------------------------------------------------------------------ on, off and brightness

    private async void OnLightsToggled(object sender, RoutedEventArgs e)
    {
        if (_updating || _switching)
        {
            return;
        }
        var on = _lights.IsOn;
        _switching = true;
        _lights.IsEnabled = false;
        _throttle.CancelPending();
        try
        {
            if (_options.SetOn is { } set)
            {
                await set(on);
            }
            else
            {
                foreach (var d in _devices)
                {
                    await MasterLights.SetDeviceOnAsync(d, on);
                }
            }
        }
        catch (Exception ex)
        {
            AppLog.Error("Lights switch", ex);
        }
        finally
        {
            _switching = false;
            _lights.IsEnabled = true;
            Sync();
        }
    }

    /// <summary>The service sets brightness together with a look, so the look has to be one Orlum can send again.</summary>
    private bool CanDim(DeviceItem d) => d.Source switch
    {
        StaticSource s => _options.SetBrightness is not null || IsOneColour(s.Colors)
            || d.Zones.All(z => DevicePreview.StaticZoneColors(d.Zones, s, z.Name) is { } c && (c.Count == 0 || IsOneColour(c))),
        EffectSource => true,
        HardwareModeSource => d.Summary.Caps.HardwareBrightness,
        _ => false,
    };

    private void OnBrightnessChanged(object sender, Microsoft.UI.Xaml.Controls.Primitives.RangeBaseValueChangedEventArgs e)
    {
        _brightnessText.Text = $"{e.NewValue:0}%";
        if (_updating)
        {
            return;
        }
        _lastInput = Stopwatch.GetTimestamp();
        var brightness = (float)(e.NewValue / 100);
        if (Pending && _pendingKey!.StartsWith(EffectPrefix, StringComparison.Ordinal))
        {
            // The devices don't show the chosen look yet: send it again with the new brightness.
            var id = _pendingKey[EffectPrefix.Length..];
            var parameters = _pendingParams;
            var colour = _pendingColour;
            _throttle.Post(async ct => App.Shell.ReportMutation(colour is not null
                ? await App.Connection.RequireClient().SetColorAsync(_selector, colour, brightness, wait: false, ct: ct)
                : await App.Connection.RequireClient().SetEffectAsync(_selector, id, parameters, brightness, wait: false, ct: ct), "Brightness"));
            return;
        }
        var looks = _devices.Where(d => IsLit(d) && CanDim(d)).Select(d => (Device: d, d.Source)).ToList();
        _throttle.Post(ct => DimAsync(looks, brightness, ct));
    }

    private async Task DimAsync(List<(DeviceItem Device, Source? Source)> looks, float brightness, CancellationToken ct)
    {
        var client = App.Connection.RequireClient();
        foreach (var (device, source) in looks)
        {
            ct.ThrowIfCancellationRequested();
            if (source is StaticSource s && !IsOneColour(s.Colors) && _options.SetBrightness is { } set)
            {
                await set(brightness, ct);
                continue;
            }
            var r = source is HardwareModeSource h
                ? await client.SetModeAsync(device.Id, h.ModeName, h.Params, brightness, wait: false, ct: ct)
                : await MasterLights.ApplyLookAsync(client, device, source, brightness);
            if (r is not null)
            {
                App.Shell.ReportMutation(r, "Brightness");
            }
        }
    }

    // ------------------------------------------------------------------ sending

    private void Post(string what, Func<OrlumClient, CancellationToken, Task<MutationResult>> send)
    {
        if (_updating)
        {
            return;
        }
        _lastInput = Stopwatch.GetTimestamp();
        _throttle.Post(async ct => App.Shell.ReportMutation(await send(App.Connection.RequireClient(), ct), what));
    }

    private void Run(string what, Func<OrlumClient, Task<MutationResult>> send)
    {
        _throttle.CancelPending();
        RunAsync(what, send).SafeFireAndForget("Lighting");
    }

    private async Task RunAsync(string what, Func<OrlumClient, Task<MutationResult>> send)
    {
        try
        {
            App.Shell.ReportMutation(await send(App.Connection.RequireClient()), what);
            App.Shell.Announce($"{what} is on");
        }
        catch (OrlumException ex)
        {
            App.Shell.ShowError($"Couldn't start {what}", ex);
            _pendingKey = null;
            Sync();
        }
    }

    public void Dispose()
    {
        foreach (var d in _devices)
        {
            d.PropertyChanged -= OnDeviceChanged;
        }
        App.Store.Refreshed -= OnStoreRefreshed;
        _throttle.Dispose();
    }
}
