// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Controls;
using Orlum.App.Services;
using Orlum.App.Views.Sections;
using Orlum.Client;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;

namespace Orlum.App.Views.DevicePanels;

/// <summary>
/// The Keyboard page for keyboards whose lights are named after their keys (add-per-key-lighting; design sample
/// "Keyboard A"): the keyboard drawn in its own form factor (full, 96 %, tenkeyless, 75 %, 65 %, 60 %) with each key in
/// its light's colour. In "Paint keys" keys are chosen by click, drag, group or keyboard and painted through
/// <c>led:</c> selectors; "Effect" shows the drawing as a live preview with the lighting section under it. The side
/// panel is the one the Mouse page uses. A keyboard whose key names are not known (yet) uses the generic layout.
/// </summary>
internal sealed class KeyboardPanel : DevicePanel
{
    private const string FallbackBase = "#fff1dc";

    private readonly List<(ToggleButton Chip, HashSet<string> Keys)> _keyGroups = [];
    private readonly List<Button> _swatches = [];
    private Dictionary<string, KeyLight>? _keys;
    private KeyboardView? _keyView;
    private SegmentedControl? _modePicker;
    private FrameworkElement? _paintTools;
    private FrameworkElement? _paintBar;
    private TextBlock? _keyCount;
    private TextBlock? _keyHint;
    private FrameworkElement? _lighting;
    private Border? _coloursCard;
    private StackPanel? _coloursBody;
    private bool _modeUpdating;
    private DeviceSidePanel? _side;
    private readonly PreviewFrame _frame = new();

    public KeyboardPanel(DevicePanelContext context)
        : base(context)
    {
    }

    public override bool ShowsHeaderPicture => !Built;

    protected override bool Build(DevicePagePlan plan)
    {
        if (Context.Memory.KeyNames.Get(Device) is not { } keys)
        {
            return false;
        }
        var device = Device;
        _keys = keys;
        var available = keys.Keys.ToHashSet(StringComparer.Ordinal);
        var form = KeyboardLayouts.Detect(available);

        _keyView = new KeyboardView { MaxHeight = 360, HorizontalAlignment = HorizontalAlignment.Center };
        _keyView.SetKeyboard(form, available);
        _keyView.SelectionChanged += (_, _) => OnKeySelectionChanged();
        _keyView.Spoken += (_, text) => App.Shell.Announce(text);

        Context.Stage.Content = BuildKeyStage(form);

        // Main column: what is painted (paint) or the lighting section (effect), then the keyboard's settings.
        var left = new StackPanel();
        _coloursBody = new StackPanel { Spacing = 8, Margin = new Thickness(0, 12, 0, 0) };
        var coloursTitle = new TextBlock { Text = "Colours on the keyboard", Style = UiFactory.S(Res.TextStyle.BodyStrong) };
        AutomationProperties.SetHeadingLevel(coloursTitle, AutomationHeadingLevel.Level2);
        var coloursPanel = new StackPanel();
        coloursPanel.Children.Add(coloursTitle);
        coloursPanel.Children.Add(_coloursBody);
        _coloursCard = UiFactory.Surface(coloursPanel, new Thickness(20, 16, 20, 18));
        AutomationProperties.SetName(_coloursCard, "Colours on the keyboard");
        left.Children.Add(_coloursCard);
        Context.Register("keys", "Key colours", _coloursCard);

        foreach (var section in plan.Sections)
        {
            if (section.Kind == DeviceSectionKind.Lighting)
            {
                _lighting = Context.CreateLighting().Section();
                left.Children.Insert(0, _lighting);
                Context.Register("lighting", "Lighting", _lighting);
                continue;
            }
            foreach (var built in PropertySections.Build(section, device.Id, Kind, Context.Bindings))
            {
                Context.AddTo(left, built);
            }
        }

        _side = new DeviceSidePanel(Context, () =>
        {
            SetKeyMode(paint: false);
            Context.Layout.BringSectionIntoView("lighting");
        });
        Context.Sections.Children.Add(UiFactory.SideBySide(left, _side.Element));

        if (Context.Memory.KeySelection is { } saved && saved.DeviceId == device.Id)
        {
            _keyView.Select(saved.Keys);
        }
        var paint = Context.Memory.KeyMode is { } m && m.DeviceId == device.Id ? m.Paint : device.Source is not (EffectSource or HardwareModeSource);
        SetKeyMode(paint, remember: false);
        UpdateLook();
        return true;
    }

    private StackPanel BuildKeyStage(KeyboardForm form)
    {
        _modePicker = new SegmentedControl();
        _modePicker.Items.Add("Paint keys");
        _modePicker.Items.Add("Effect");
        AutomationProperties.SetName(_modePicker, "What the picture is for");
        _modePicker.SelectionChanged += (_, _) =>
        {
            if (!_modeUpdating && _modePicker.SelectedIndex >= 0)
            {
                SetKeyMode(_modePicker.SelectedIndex == 0);
            }
        };

        _keyCount = UiFactory.Caption();
        _keyCount.VerticalAlignment = VerticalAlignment.Center;
        var swatches = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6, VerticalAlignment = VerticalAlignment.Center };
        foreach (var (name, hex) in QuickColours.Standard)
        {
            var b = UiFactory.Swatch(name, hex, () => PaintKeysAsync(hex, name).SafeFireAndForget("PaintKeys"));
            _swatches.Add(b);
            swatches.Children.Add(b);
        }
        swatches.Children.Add(UiFactory.CustomColourButton((hex, name) => PaintKeysAsync(hex, name).SafeFireAndForget("PaintKeys"), "Paint"));
        AutomationProperties.SetName(swatches, "Paint with");

        var top = new Grid { ColumnSpacing = 14 };
        top.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        top.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        top.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        top.Children.Add(_modePicker);
        Grid.SetColumn(_keyCount, 1);
        top.Children.Add(_keyCount);
        Grid.SetColumn(swatches, 2);
        top.Children.Add(swatches);
        _paintTools = swatches;

        // Groups under the drawing.
        var keyView = _keyView!;
        var chips = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6 };
        var available = keyView.AvailableKeys;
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
                if (keyView.Selection.Count == ids.Count && ids.SetEquals(keyView.Selection))
                {
                    keyView.ClearSelection();
                }
                else
                {
                    keyView.Select(ids);
                }
                App.Shell.Announce($"{keyView.Selection.Count} keys chosen");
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
            keyView.ClearSelection();
            App.Shell.Announce("No keys chosen");
        };
        var chooseLabel = UiFactory.Caption("Choose");
        chooseLabel.VerticalAlignment = VerticalAlignment.Center;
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

        _keyHint = new TextBlock { Style = UiFactory.S(Res.TextStyle.Caption), HorizontalAlignment = HorizontalAlignment.Center, TextWrapping = TextWrapping.Wrap, TextAlignment = TextAlignment.Center };
        ThemeBrushes.Bind(_keyHint, TextBlock.ForegroundProperty, Res.Brush.TextTertiary);

        var stage = new StackPanel { Spacing = 14 };
        stage.Children.Add(top);
        stage.Children.Add(keyView);
        stage.Children.Add(bar);
        stage.Children.Add(_keyHint);
        AutomationProperties.SetName(stage, $"{KeyboardLayouts.FormName(form)} keyboard");
        return stage;
    }

    private void SetKeyMode(bool paint, bool remember = true)
    {
        if (_keyView is null)
        {
            return;
        }
        if (remember)
        {
            Context.Memory.KeyMode = (Device.Id, paint);
        }
        _modeUpdating = true;
        if (_modePicker is not null)
        {
            _modePicker.SelectedIndex = paint ? 0 : 1;
        }
        _modeUpdating = false;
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
        if (_coloursCard is not null)
        {
            _coloursCard.Visibility = show;
        }
        if (_lighting is not null)
        {
            _lighting.Visibility = paint ? Visibility.Collapsed : Visibility.Visible;
        }
        UpdateKeyHint();
        UpdateKeyColours();
    }

    private void UpdateKeyHint()
    {
        if (_keyHint is null || _keyView is null)
        {
            return;
        }
        var look = DevicePreview.Describe(Device.Source, App.Store.Effects);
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
        if (Device.Source is not StaticSource { Colors.Count: > 0 } s || _keys is null)
        {
            return null;
        }
        var offsets = new Dictionary<string, int>(StringComparer.Ordinal);
        var at = 0;
        foreach (var z in Device.Zones)
        {
            offsets[z.Name] = at;
            at += Math.Max(0, z.LedCount);
        }
        var result = new Dictionary<string, string>(StringComparer.Ordinal);
        foreach (var (id, k) in _keys)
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
        if (_keyView is null || _swatches.Count == 0)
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
        UiFactory.MarkSwatches(_swatches, shared, Context.Owner);
    }

    /// <summary>"Colours on the keyboard": each colour, how many keys have it, and a button to choose those keys.</summary>
    private void UpdateKeyColours()
    {
        if (_coloursBody is null || _keyView is null)
        {
            return;
        }
        _coloursBody.Children.Clear();
        var colours = StaticKeyColours();
        if (colours is null)
        {
            var note = UiFactory.Caption(Device.Source is EffectSource or HardwareModeSource
                ? $"The keyboard is showing {DevicePreview.Describe(Device.Source, App.Store.Effects).ToLowerInvariant()}. Paint keys to give them colours of their own; the other keys keep its colour."
                : "No keys have a colour from Orlum yet. Choose keys above and pick a colour.");
            note.TextWrapping = TextWrapping.Wrap;
            _coloursBody.Children.Add(note);
            return;
        }
        var keyView = _keyView;
        var drawn = keyView.AvailableKeys.ToHashSet(StringComparer.Ordinal);
        foreach (var group in colours.Where(c => drawn.Contains(c.Key)).GroupBy(c => c.Value).OrderByDescending(g => g.Count()).Take(8))
        {
            var ids = group.Select(g => g.Key).ToList();
            var dot = new Ellipse { Width = 18, Height = 18, Fill = new SolidColorBrush(UiFactory.Hex(group.Key)), StrokeThickness = 1, VerticalAlignment = VerticalAlignment.Center };
            ThemeBrushes.Bind(dot, Shape.StrokeProperty, Res.Brush.CardStroke);
            var name = ColorNames.Describe(group.Key);
            var text = new TextBlock { Text = name, Style = UiFactory.S(Res.TextStyle.Body), VerticalAlignment = VerticalAlignment.Center };
            var count = UiFactory.Caption(ids.Count == 1 ? KeyboardLayouts.SpokenName(ids[0]) : $"{ids.Count} keys");
            count.VerticalAlignment = VerticalAlignment.Center;
            var choose = new Button { Content = "Choose", Padding = new Thickness(10, 3, 10, 4), MinHeight = 0 };
            AutomationProperties.SetName(choose, $"Choose the {name.ToLowerInvariant()} keys");
            choose.Click += (_, _) =>
            {
                SetKeyMode(paint: true);
                keyView.Select(ids);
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
            _coloursBody.Children.Add(row);
        }
    }

    /// <summary>
    /// Paint the chosen keys (or the whole keyboard when none are chosen). If the keyboard shows an effect, its colour
    /// (or warm white) first becomes the colour of every key, so the other keys do not go dark (design D3).
    /// </summary>
    private async Task PaintKeysAsync(string hex, string name)
    {
        if (_keys is not { } keys || _keyView is null)
        {
            return;
        }
        var device = Device;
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
            var selector = string.Join(",", chosen.Where(keys.ContainsKey).Select(id => LedSelectors.Led(device.Id, keys[id].Zone, keys[id].Led)));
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

    // ------------------------------------------------------------------ preview and live state

    public override void RenderPreview(double timeSeconds)
    {
        if (_keyView is null || _keys is null)
        {
            return;
        }
        // Keys stay readable at low brightness: the drawing shows the colour, the slider says how bright it is.
        var lit = Device.Source is not OffSource;
        var shown = lit ? 0.45f + 0.55f * Math.Clamp(Device.Brightness, 0f, 1f) : 0f;
        _frame.Render(Device.Zones, Device.Source, shown, timeSeconds);
        var frame = _frame.ByZone;
        var keys = _keys;
        _keyView.SetColours(id =>
            keys.TryGetValue(id, out var k) && frame.TryGetValue(k.Zone, out var colours) && k.ZoneIndex < colours.Count
                ? colours[k.ZoneIndex]
                : null);
    }

    /// <summary>The hint, the colour list, the ringed swatch and the side panel follow the device's look.</summary>
    public override void UpdateLook()
    {
        UpdateKeyHint();
        UpdateKeyColours();
        MarkPaintSwatch();
        OnKeySelectionChanged();
        _side?.Update();
    }

    protected override void Dispose(bool disposing)
    {
        if (disposing)
        {
            if (_keyView is not null)
            {
                Context.Memory.KeySelection = (Device.Id, _keyView.Selection.ToArray());
            }
            _side?.Dispose();
        }
        base.Dispose(disposing);
    }
}
