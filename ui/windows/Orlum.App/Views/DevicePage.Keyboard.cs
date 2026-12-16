// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Text;
using Orlum.App.Controls;
using Orlum.App.Services;
using Orlum.App.Views.Sections;
using Orlum.Client;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;

namespace Orlum.App.Views;

/// <summary>
/// The Keyboard page for keyboards whose lights are named after their keys (add-per-key-lighting; design sample
/// "Keyboard A"): the keyboard drawn in its own form factor (full, 96 %, tenkeyless, 75 %, 65 %, 60 %) with each key in
/// its light's colour. In "Paint keys" keys are chosen by click, drag, group or keyboard and painted through
/// <c>led:</c> selectors; "Effect" shows the drawing as a live preview with the lighting section under it. The side
/// panel is the one the Mouse page uses. Light names come from <c>devices.get</c> once per device and zone set.
/// </summary>
public sealed partial class DevicePage
{
    private sealed record KeyLight(string Zone, string Led, int ZoneIndex);

    private sealed record KeyNames(string Signature, Dictionary<string, KeyLight>? Keys);

    private const string FallbackBase = "#fff1dc";

    private readonly Dictionary<string, KeyNames> _keyNames = new(StringComparer.Ordinal);
    private readonly HashSet<string> _keyFetching = new(StringComparer.Ordinal);
    private (string DeviceId, bool Paint)? _keyMode;
    private (string DeviceId, string[] Keys)? _keySelection;

    // Built per page build (BuildKeyboard); cleared by DisposeKeyboard.
    private Dictionary<string, KeyLight>? _keyboard;
    private KeyboardView? _keyView;
    private SegmentedControl? _keyModePicker;
    private FrameworkElement? _paintTools;
    private FrameworkElement? _paintBar;
    private TextBlock? _keyCount;
    private TextBlock? _keyHint;
    private StackPanel? _keySwatches;
    private readonly List<(ToggleButton Chip, HashSet<string> Keys)> _keyGroups = [];
    private FrameworkElement? _keyLighting;
    private Border? _keyColoursCard;
    private StackPanel? _keyColoursBody;
    private bool _keyModeUpdating;

    private void DisposeKeyboard()
    {
        if (_keyView is not null && _device is not null)
        {
            _keySelection = (_device.Id, _keyView.Selection.ToArray());
        }
        _keyboard = null;
        _keyView = null;
        _keyModePicker = null;
        _paintTools = null;
        _paintBar = null;
        _keyCount = null;
        _keyHint = null;
        _keySwatches = null;
        _keyGroups.Clear();
        _keyLighting = null;
        _keyColoursCard = null;
        _keyColoursBody = null;
    }

    // ------------------------------------------------------------------ which keys the keyboard has

    /// <summary>
    /// The keyboard's lights by key id, or null when it is not a keyboard, its light names are not known yet (they
    /// are fetched and the page rebuilds) or too few of them are keys.
    /// </summary>
    private Dictionary<string, KeyLight>? KeyboardKeys()
    {
        if (_kind != DeviceKinds.Keyboard || _device is not { } device || device.Zones.Count == 0)
        {
            return null;
        }
        var signature = string.Join(",", device.Zones.Select(z => $"{z.Name}:{z.LedCount}"));
        if (_keyNames.TryGetValue(device.Id, out var known) && known.Signature == signature)
        {
            return known.Keys;
        }
        if (_keyFetching.Add(device.Id))
        {
            FetchKeyNamesAsync(device.Id, signature, device.Zones.ToList()).SafeFireAndForget("FetchKeyNames");
        }
        return null;
    }

    private async Task FetchKeyNamesAsync(string id, string signature, List<ZoneSummary> zones)
    {
        Dictionary<string, KeyLight>? keys = null;
        try
        {
            var detail = await App.Connection.RequireClient().GetDeviceAsync(id);
            var drawable = Enum.GetValues<KeyboardForm>().SelectMany(KeyboardLayouts.Layout).SelectMany(k => k.Ids).ToHashSet(StringComparer.Ordinal);
            var map = new Dictionary<string, KeyLight>(StringComparer.Ordinal);
            foreach (var zone in zones)
            {
                if (detail.ZoneLeds.FirstOrDefault(z => z.Zone == zone.Name) is not { } leds)
                {
                    continue;
                }
                for (var i = 0; i < leds.Leds.Count; i++)
                {
                    map.TryAdd(KeyboardLayouts.Normalize(leds.Leds[i].Name), new KeyLight(zone.Name, leds.Leds[i].Name, i));
                }
            }
            keys = map.Keys.Count(drawable.Contains) >= KeyboardLayouts.MinRecognisedKeys ? map : null;
        }
        catch (Exception ex)
        {
            System.Diagnostics.Debug.WriteLine($"Keyboard key names for {id}: {ex.Message}");
        }
        DispatcherQueue.TryEnqueue(() =>
        {
            _keyFetching.Remove(id);
            _keyNames[id] = new KeyNames(signature, keys);
            if (keys is not null && _device?.Id == id)
            {
                Rebuild(force: true);
            }
        });
    }

    // ------------------------------------------------------------------ layout

    private void BuildKeyboard(DevicePagePlan plan, Dictionary<string, KeyLight> keys)
    {
        var device = _device!;
        _keyboard = keys;
        var available = keys.Keys.ToHashSet(StringComparer.Ordinal);
        var form = KeyboardLayouts.Detect(available);

        _keyView = new KeyboardView { MaxHeight = 360, HorizontalAlignment = HorizontalAlignment.Center };
        _keyView.SetKeyboard(form, available);
        _keyView.SelectionChanged += (_, _) => OnKeySelectionChanged();
        _keyView.Spoken += (_, text) => App.Shell.Announce(text);

        KeyboardHost.Content = BuildKeyStage(form);

        // Main column: what is painted (paint) or the lighting section (effect), then the keyboard's settings.
        var left = new StackPanel();
        _keyColoursBody = new StackPanel { Spacing = 8, Margin = new Thickness(0, 12, 0, 0) };
        var coloursTitle = new TextBlock { Text = "Colours on the keyboard", Style = S("LsBodyStrongTextStyle") };
        AutomationProperties.SetHeadingLevel(coloursTitle, Microsoft.UI.Xaml.Automation.Peers.AutomationHeadingLevel.Level2);
        var coloursPanel = new StackPanel();
        coloursPanel.Children.Add(coloursTitle);
        coloursPanel.Children.Add(_keyColoursBody);
        _keyColoursCard = Surface(coloursPanel, new Thickness(20, 16, 20, 18));
        AutomationProperties.SetName(_keyColoursCard, "Colours on the keyboard");
        left.Children.Add(_keyColoursCard);
        PageLayout.RegisterSection("keys", "Key colours", _keyColoursCard);

        foreach (var section in plan.Sections)
        {
            if (section.Kind == DeviceSectionKind.Lighting)
            {
                _lighting = new LightingSection(device, Art.ZoneNames);
                _keyLighting = _lighting.Element;
                left.Children.Insert(0, _keyLighting);
                PageLayout.RegisterSection("lighting", "Lighting", _keyLighting);
                continue;
            }
            foreach (var built in PropertySections.Build(section, device.Id, _kind, _sectionBindings))
            {
                left.Children.Add(built.Element);
                PageLayout.RegisterSection(built.Key, built.Title, built.Element);
            }
        }

        var side = BuildDeviceSide(device, () =>
        {
            SetKeyMode(paint: false);
            PageLayout.BringSectionIntoView("lighting");
        });
        Sections.Children.Add(SideBySide(left, side));

        if (_keySelection is { } saved && saved.DeviceId == device.Id)
        {
            _keyView.Select(saved.Keys);
        }
        var paint = _keyMode is { } m && m.DeviceId == device.Id ? m.Paint : device.Source is not (EffectSource or HardwareModeSource);
        SetKeyMode(paint, remember: false);
        UpdateSidePanel();
    }

    private FrameworkElement BuildKeyStage(KeyboardForm form)
    {
        _keyModePicker = new SegmentedControl();
        _keyModePicker.Items.Add("Paint keys");
        _keyModePicker.Items.Add("Effect");
        AutomationProperties.SetName(_keyModePicker, "What the picture is for");
        _keyModePicker.SelectionChanged += (_, _) =>
        {
            if (!_keyModeUpdating && _keyModePicker.SelectedIndex >= 0)
            {
                SetKeyMode(_keyModePicker.SelectedIndex == 0);
            }
        };

        _keyCount = new TextBlock { Style = S("LsCaptionTextStyle"), VerticalAlignment = VerticalAlignment.Center };
        ThemeBrushes.Bind(_keyCount, TextBlock.ForegroundProperty, "LsTextSecondaryBrush");
        _keySwatches = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6, VerticalAlignment = VerticalAlignment.Center };
        foreach (var (name, hex) in MouseColours)
        {
            _keySwatches.Children.Add(Swatch(name, hex, () => PaintKeys(hex, name)));
        }
        _keySwatches.Children.Add(CustomColourButton());
        AutomationProperties.SetName(_keySwatches, "Paint with");

        var top = new Grid { ColumnSpacing = 14 };
        top.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        top.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        top.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        top.Children.Add(_keyModePicker);
        Grid.SetColumn(_keyCount, 1);
        top.Children.Add(_keyCount);
        Grid.SetColumn(_keySwatches, 2);
        top.Children.Add(_keySwatches);
        _paintTools = _keySwatches;

        // Groups under the drawing.
        var chips = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6 };
        var available = _keyView!.AvailableKeys;
        foreach (var (name, contains) in KeyboardLayouts.Groups)
        {
            var ids = available.Where(contains).ToHashSet(StringComparer.Ordinal);
            if (ids.Count == 0)
            {
                continue;
            }
            var chip = new ToggleButton { Content = name, Padding = new Thickness(12, 4, 12, 5), CornerRadius = new CornerRadius(14), MinHeight = 0 };
            AutomationProperties.SetName(chip, $"Choose {name.ToLowerInvariant()}");
            chip.Click += (_, _) =>
            {
                if (_keyView.Selection.Count == ids.Count && ids.SetEquals(_keyView.Selection))
                {
                    _keyView.ClearSelection();
                }
                else
                {
                    _keyView.Select(ids);
                }
                App.Shell.Announce($"{_keyView.Selection.Count} keys chosen");
            };
            _keyGroups.Add((chip, ids));
            chips.Children.Add(chip);
        }
        var chipScroller = new ScrollViewer
        {
            Content = chips,
            HorizontalScrollBarVisibility = ScrollBarVisibility.Auto,
            HorizontalScrollMode = ScrollMode.Auto,
            VerticalScrollBarVisibility = ScrollBarVisibility.Disabled,
            VerticalScrollMode = ScrollMode.Disabled,
        };
        AutomationProperties.SetName(chipScroller, "Choose a group of keys");
        var clear = new Button { Content = "Clear", VerticalAlignment = VerticalAlignment.Center };
        AutomationProperties.SetName(clear, "Clear the chosen keys");
        clear.Click += (_, _) =>
        {
            _keyView.ClearSelection();
            App.Shell.Announce("No keys chosen");
        };
        var chooseLabel = new TextBlock { Text = "Choose", Style = S("LsCaptionTextStyle"), VerticalAlignment = VerticalAlignment.Center };
        ThemeBrushes.Bind(chooseLabel, TextBlock.ForegroundProperty, "LsTextSecondaryBrush");
        var bar = new Grid { ColumnSpacing = 10 };
        bar.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        bar.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        bar.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        bar.Children.Add(chooseLabel);
        Grid.SetColumn(chipScroller, 1);
        bar.Children.Add(chipScroller);
        Grid.SetColumn(clear, 2);
        bar.Children.Add(clear);
        _paintBar = bar;

        _keyHint = new TextBlock { Style = S("LsCaptionTextStyle"), HorizontalAlignment = HorizontalAlignment.Center, TextWrapping = TextWrapping.Wrap, TextAlignment = TextAlignment.Center };
        ThemeBrushes.Bind(_keyHint, TextBlock.ForegroundProperty, "LsTextTertiaryBrush");

        var stage = new StackPanel { Spacing = 14 };
        stage.Children.Add(top);
        stage.Children.Add(_keyView);
        stage.Children.Add(bar);
        stage.Children.Add(_keyHint);
        AutomationProperties.SetName(stage, $"{KeyboardLayouts.FormName(form)} keyboard");
        return stage;
    }

    internal static Button Swatch(string name, string hex, Action onClick)
    {
        var dot = new Ellipse { Width = 24, Height = 24, Fill = new SolidColorBrush(Hex(hex)), StrokeThickness = 1 };
        ThemeBrushes.Bind(dot, Shape.StrokeProperty, "LsCardStrokeBrush");
        var b = new Button
        {
            Content = dot,
            Tag = hex,
            Padding = new Thickness(2),
            CornerRadius = new CornerRadius(16),
            BorderThickness = new Thickness(2),
            Background = new SolidColorBrush(Microsoft.UI.Colors.Transparent),
        };
        AutomationProperties.SetName(b, name);
        ToolTipService.SetToolTip(b, name);
        b.Click += (_, _) => onClick();
        return b;
    }

    /// <summary>"+": any colour from a picker, used when the user presses the button under it (Paint by default).</summary>
    private Button CustomColourButton(Action<string, string>? use = null, string action = "Paint")
    {
        var picker = new ColorPicker
        {
            Color = Hex("#4aa3ff"),
            IsAlphaEnabled = false,
            IsAlphaSliderVisible = false,
            IsAlphaTextInputVisible = false,
            IsMoreButtonVisible = false,
            IsColorChannelTextInputVisible = false,
            IsHexInputVisible = true,
        };
        var flyout = new Flyout();
        var paint = new Button { Content = action, Style = S("AccentButtonStyle"), HorizontalAlignment = HorizontalAlignment.Stretch };
        paint.Click += (_, _) =>
        {
            var c = picker.Color;
            flyout.Hide();
            var hex = ColorUtil.ToHex(c.R, c.G, c.B);
            var name = ColorNames.Describe(hex).ToLowerInvariant();
            if (use is not null)
            {
                use(hex, name);
            }
            else
            {
                PaintKeys(hex, name);
            }
        };
        var panel = new StackPanel { Spacing = 12 };
        panel.Children.Add(picker);
        panel.Children.Add(paint);
        flyout.Content = panel;
        var icon = new FontIcon { Glyph = "", FontSize = 12 };
        var b = new Button
        {
            Content = icon,
            Width = 32,
            Height = 32,
            Padding = new Thickness(0),
            CornerRadius = new CornerRadius(16),
            Flyout = flyout,
        };
        AutomationProperties.SetName(b, "Another colour");
        ToolTipService.SetToolTip(b, "Another colour");
        return b;
    }

    private void SetKeyMode(bool paint, bool remember = true)
    {
        if (_keyView is null || _device is null)
        {
            return;
        }
        if (remember)
        {
            _keyMode = (_device.Id, paint);
        }
        _keyModeUpdating = true;
        if (_keyModePicker is not null)
        {
            _keyModePicker.SelectedIndex = paint ? 0 : 1;
        }
        _keyModeUpdating = false;
        _keyView.IsPaintable = paint;
        var show = paint ? Visibility.Visible : Visibility.Collapsed;
        if (_paintTools is not null)
        {
            _paintTools.Visibility = show;
        }
        if (_paintBar is not null)
        {
            _paintBar.Visibility = show;
        }
        if (_keyCount is not null)
        {
            _keyCount.Visibility = show;
        }
        if (_keyColoursCard is not null)
        {
            _keyColoursCard.Visibility = show;
        }
        if (_keyLighting is not null)
        {
            _keyLighting.Visibility = paint ? Visibility.Collapsed : Visibility.Visible;
        }
        UpdateKeyHint();
        UpdateKeyColours();
    }

    private void UpdateKeyHint()
    {
        if (_keyHint is null || _keyView is null || _device is null)
        {
            return;
        }
        var look = DevicePreview.Describe(_device.Source, App.Store.Effects);
        _keyHint.Text = _keyView.IsPaintable
            ? "Click or drag across keys to choose them, then pick a colour. With no keys chosen, a colour paints the whole keyboard."
            : $"Preview · {look}";
    }

    // ------------------------------------------------------------------ selection and painting

    private void OnKeySelectionChanged()
    {
        if (_keyView is null || _keyCount is null)
        {
            return;
        }
        var n = _keyView.Selection.Count;
        _keyCount.Text = n switch
        {
            0 => "No keys chosen",
            1 => $"{KeyboardLayouts.SpokenName(_keyView.Selection.First())} chosen",
            _ => $"{n} keys chosen",
        };
        foreach (var (chip, ids) in _keyGroups)
        {
            chip.IsChecked = n == ids.Count && ids.SetEquals(_keyView.Selection);
        }
        MarkPaintSwatch();
    }

    /// <summary>The colour of each key from the static colours, or null when the keyboard shows an effect.</summary>
    private Dictionary<string, string>? StaticKeyColours()
    {
        if (_device?.Source is not StaticSource { Colors.Count: > 0 } s || _keyboard is null)
        {
            return null;
        }
        var offsets = new Dictionary<string, int>(StringComparer.Ordinal);
        var at = 0;
        foreach (var z in _device.Zones)
        {
            offsets[z.Name] = at;
            at += Math.Max(0, z.LedCount);
        }
        var result = new Dictionary<string, string>(StringComparer.Ordinal);
        foreach (var (id, k) in _keyboard)
        {
            if (offsets.TryGetValue(k.Zone, out var o))
            {
                var i = o + k.ZoneIndex;
                result[id] = (s.Colors.Count == 1 ? s.Colors[0] : i < s.Colors.Count ? s.Colors[i] : s.Colors[^1]).ToLowerInvariant();
            }
        }
        return result;
    }

    /// <summary>Ring the quick colour every chosen key already has.</summary>
    private void MarkPaintSwatch()
    {
        if (_keySwatches is null || _keyView is null)
        {
            return;
        }
        var colours = StaticKeyColours();
        string? shared = null;
        if (colours is not null)
        {
            var ids = _keyView.Selection.Count > 0 ? _keyView.Selection : (IEnumerable<string>)colours.Keys;
            var distinct = ids.Select(id => colours.GetValueOrDefault(id)).Distinct().ToList();
            shared = distinct.Count == 1 ? distinct[0] : null;
        }
        foreach (var b in _keySwatches.Children.OfType<Button>().Where(b => b.Tag is string))
        {
            var on = shared is not null && string.Equals((string)b.Tag, shared, StringComparison.OrdinalIgnoreCase);
            b.BorderBrush = on ? ThemeBrushes.Resolve(this, "LsTextPrimaryBrush") : new SolidColorBrush(Microsoft.UI.Colors.Transparent);
            AutomationProperties.SetItemStatus(b, on ? "In use" : "");
        }
    }

    /// <summary>"Colours on the keyboard": each colour, how many keys have it, and a button to choose those keys.</summary>
    private void UpdateKeyColours()
    {
        if (_keyColoursBody is null || _keyView is null || _device is null)
        {
            return;
        }
        _keyColoursBody.Children.Clear();
        var colours = StaticKeyColours();
        if (colours is null)
        {
            var note = new TextBlock
            {
                Text = _device.Source is EffectSource or HardwareModeSource
                    ? $"The keyboard is showing {DevicePreview.Describe(_device.Source, App.Store.Effects).ToLowerInvariant()}. Paint keys to give them colours of their own; the other keys keep its colour."
                    : "No keys have a colour from Orlum yet. Choose keys above and pick a colour.",
                Style = S("LsCaptionTextStyle"),
                TextWrapping = TextWrapping.Wrap,
            };
            ThemeBrushes.Bind(note, TextBlock.ForegroundProperty, "LsTextSecondaryBrush");
            _keyColoursBody.Children.Add(note);
            return;
        }
        var drawn = _keyView.AvailableKeys.ToHashSet(StringComparer.Ordinal);
        foreach (var group in colours.Where(c => drawn.Contains(c.Key)).GroupBy(c => c.Value).OrderByDescending(g => g.Count()).Take(8))
        {
            var ids = group.Select(g => g.Key).ToList();
            var dot = new Ellipse { Width = 18, Height = 18, Fill = new SolidColorBrush(Hex(group.Key)), StrokeThickness = 1, VerticalAlignment = VerticalAlignment.Center };
            ThemeBrushes.Bind(dot, Shape.StrokeProperty, "LsCardStrokeBrush");
            var name = ColorNames.Describe(group.Key);
            var text = new TextBlock { Text = name, Style = S("LsBodyTextStyle"), VerticalAlignment = VerticalAlignment.Center };
            var count = new TextBlock { Text = ids.Count == 1 ? KeyboardLayouts.SpokenName(ids[0]) : $"{ids.Count} keys", Style = S("LsCaptionTextStyle"), VerticalAlignment = VerticalAlignment.Center };
            ThemeBrushes.Bind(count, TextBlock.ForegroundProperty, "LsTextSecondaryBrush");
            var choose = new Button { Content = "Choose", Padding = new Thickness(10, 3, 10, 4), MinHeight = 0 };
            AutomationProperties.SetName(choose, $"Choose the {name.ToLowerInvariant()} keys");
            choose.Click += (_, _) =>
            {
                SetKeyMode(paint: true);
                _keyView.Select(ids);
                App.Shell.Announce($"{ids.Count} {name.ToLowerInvariant()} keys chosen");
            };
            var row = new Grid { ColumnSpacing = 12 };
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            row.Children.Add(dot);
            Grid.SetColumn(text, 1);
            row.Children.Add(text);
            Grid.SetColumn(count, 2);
            row.Children.Add(count);
            Grid.SetColumn(choose, 3);
            row.Children.Add(choose);
            _keyColoursBody.Children.Add(row);
        }
    }

    /// <summary>
    /// Paint the chosen keys (or the whole keyboard when none are chosen). If the keyboard shows an effect, its colour
    /// (or warm white) first becomes the colour of every key, so the other keys do not go dark (design D3).
    /// </summary>
    private async void PaintKeys(string hex, string name)
    {
        if (_device is not { } device || _keyboard is not { } keys || _keyView is null)
        {
            return;
        }
        var chosen = _keyView.Selection.ToList();
        var brightness = device.Source is null or OffSource || device.Brightness <= 0 ? 1f : device.Brightness;
        try
        {
            var client = App.Connection.RequireClient();
            if (chosen.Count == 0 || chosen.Count >= keys.Count)
            {
                App.Shell.ReportMutation(await client.SetColorAsync(device.Id, hex, brightness, wait: false), "Colour");
                App.Shell.Announce($"Keyboard {name.ToLowerInvariant()}");
                return;
            }
            // Over an effect the other keys keep its colour; when the lights are off (or not set
            // by Orlum) the daemon leaves the other keys dark, so only the chosen keys light up.
            if (device.Source is EffectSource or HardwareModeSource)
            {
                var first = await client.SetColorAsync(device.Id, BaseColour(device.Source), brightness, wait: false);
                if (first.Devices.Any(d => d.Outcome == Outcome.Failed))
                {
                    App.Shell.ReportMutation(first, "Colour");
                    return;
                }
            }
            var selector = string.Join(",", chosen.Where(keys.ContainsKey).Select(id => LedSelector(device.Id, keys[id])));
            App.Shell.ReportMutation(await client.SetColorAsync(selector, hex, brightness, wait: false), "Key colour");
            App.Shell.Announce(chosen.Count == 1
                ? $"{KeyboardLayouts.SpokenName(chosen[0])} {name.ToLowerInvariant()}"
                : $"{chosen.Count} keys {name.ToLowerInvariant()}");
        }
        catch (Exception ex)
        {
            App.Shell.ShowMessage(InfoBarSeverity.Warning, "Couldn't colour the keys", ex.Message);
        }
    }

    private static string BaseColour(Source? source) =>
        source is EffectSource e && e.Params.TryGetValue("color", out var c) && c.ValueKind == System.Text.Json.JsonValueKind.String
            && c.GetString() is { } hex && ColorUtil.TryParseHex(hex, out _, out _, out _)
            ? hex
            : FallbackBase;

    /// <summary><c>led:&lt;id&gt;/&lt;zone&gt;/&lt;light&gt;</c> with the selector grammar's quoting.</summary>
    internal static string LedSelector(string deviceId, string zone, string led) =>
        $"led:{deviceId}/{Quote(zone, slash: true)}/{Quote(led, slash: false)}";

    private static string LedSelector(string deviceId, KeyLight k) => LedSelector(deviceId, k.Zone, k.Led);

    private static string Quote(string value, bool slash)
    {
        var needs = value.Length == 0 || char.IsWhiteSpace(value[0]) || char.IsWhiteSpace(value[^1])
            || value.IndexOfAny(slash ? [',', '"', '\\', '/'] : [',', '"', '\\']) >= 0;
        if (!needs)
        {
            return value;
        }
        var sb = new StringBuilder("\"");
        foreach (var ch in value)
        {
            if (ch is '"' or '\\')
            {
                sb.Append('\\');
            }
            sb.Append(ch);
        }
        return sb.Append('"').ToString();
    }

    // ------------------------------------------------------------------ preview

    private void RenderKeyboardPreview(double t)
    {
        if (_keyView is null || _keyboard is null || _device is null)
        {
            return;
        }
        // Keys stay readable at low brightness: the drawing shows the colour, the slider says how bright it is.
        var lit = _device.Source is not OffSource;
        var shown = lit ? 0.45f + 0.55f * Math.Clamp(_device.Brightness, 0f, 1f) : 0f;
        var frame = DevicePreview.ZoneColors(_device.Zones, _device.Source, shown, t);
        var keys = _keyboard;
        _keyView.SetColours(id =>
            keys.TryGetValue(id, out var k) && frame.TryGetValue(k.Zone, out var colours) && k.ZoneIndex < colours.Count
                ? colours[k.ZoneIndex]
                : null);
    }

    /// <summary>Called when the device's look changes: the hint, the colour list and the ringed swatch.</summary>
    private void UpdateKeyboardPanel()
    {
        UpdateKeyHint();
        UpdateKeyColours();
        MarkPaintSwatch();
        OnKeySelectionChanged();
    }
}
