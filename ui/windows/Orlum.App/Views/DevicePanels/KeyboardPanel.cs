// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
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

namespace Orlum.App.Views.DevicePanels;

/// <summary>
/// The Keyboard page for keyboards whose lights are named after their keys (add-per-key-lighting): the keyboard drawn
/// key by key in its own form factor, as wide as the page, always showing what its lights do; under it the shared
/// lighting cards. "Paint each key" is one entry of the Effect list: while it is chosen the keys can be chosen on the
/// drawing (click, drag, keyboard) or by quick selection and painted, every step can be undone, and the painted look is
/// kept for this app session so trying another effect and coming back brings it back. A keyboard whose key names are
/// not known (yet) uses the generic layout.
/// </summary>
internal sealed class KeyboardPanel : DevicePanel
{
    private const string FallbackBase = "#fff1dc";
    private const string PaintName = "Paint each key";

    /// <summary>What was painted, per keyboard, for as long as the app runs (the page is rebuilt often).</summary>
    private sealed class PaintSession
    {
        /// <summary>The user chose "Paint each key" and has not picked another entry since.</summary>
        public bool Active { get; set; }

        /// <summary>The last painted look, to come back to.</summary>
        public Dictionary<string, string>? Look { get; set; }

        /// <summary>How bright it was.</summary>
        public float Brightness { get; set; } = 1f;

        /// <summary>Earlier looks: a painted look, or any other look (an effect) to go back to.</summary>
        public UndoHistory<(Dictionary<string, string>? Keys, Source? Other)> History { get; } = new();
    }

    private static readonly Dictionary<string, PaintSession> s_sessions = new(StringComparer.Ordinal);

    private readonly List<(ToggleButton Chip, HashSet<string> Keys)> _quick = [];
    private Dictionary<string, KeyLight>? _keys;
    private KeyboardView? _keyView;
    private SettingsRow? _chooseRow;
    private SettingsRow? _paintRow;
    private ColourSwatches? _paintSwatches;
    private SettingsRow? _byColourRow;
    private StackPanel? _byColour;
    private SettingsRow? _undoRow;
    private Button? _undo;
    private string _byColourSignature = "";
    private bool _busy;
    private readonly PreviewFrame _frame = new();

    public KeyboardPanel(DevicePanelContext context)
        : base(context)
    {
    }

    public override bool ShowsHeaderPicture => !Built;

    private PaintSession Session
    {
        get
        {
            if (!s_sessions.TryGetValue(Device.Id, out var s))
            {
                s = new PaintSession();
                s_sessions[Device.Id] = s;
            }
            return s;
        }
    }

    protected override bool Build(DevicePagePlan plan)
    {
        if (Context.Memory.KeyNames.Get(Device) is not { } keys)
        {
            return false;
        }
        _keys = keys;
        var available = keys.Keys.ToHashSet(StringComparer.Ordinal);
        var form = KeyboardLayouts.Detect(available);

        _keyView = new KeyboardView { HorizontalAlignment = HorizontalAlignment.Stretch, Margin = new Thickness(0, 4, 0, 8) };
        _keyView.SetKeyboard(form, available);
        _keyView.SelectionChanged += (_, _) => OnKeySelectionChanged();
        _keyView.Spoken += (_, text) => App.Shell.Announce(text);
        _keyView.UndoRequested += (_, _) => UndoAsync().SafeFireAndForget("UndoKeys");
        if (Context.Memory.KeySelection is { } saved && saved.DeviceId == Device.Id)
        {
            _keyView.Select(saved.Keys);
        }
        Context.Stage.Content = _keyView;
        Context.Register("keys", "Keys", _keyView);

        foreach (var section in plan.Sections)
        {
            if (section.Kind == DeviceSectionKind.Lighting)
            {
                var paint = new LightingChoice(PaintName, "Choose keys on the keyboard above, then a colour",
                    IsPainting, ChoosePainting, PaintRows, () => Session.Active = false);
                var editor = Context.CreateLighting(paint, SetBrightnessAsync, SetOnAsync);
                Context.AddTo(Context.Sections, new BuiltSection("lighting", "Lighting", editor.Section()));
                continue;
            }
            if (section.Kind == DeviceSectionKind.Battery)
            {
                // The header shows the battery.
                continue;
            }
            foreach (var built in PropertySections.Build(section, Device.Id, Kind, Context.Bindings))
            {
                Context.AddTo(Context.Sections, built);
            }
        }
        UpdateLook();
        return true;
    }

    // ------------------------------------------------------------------ "Paint each key" in the effect list

    /// <summary>The keyboard shows keys painted by Orlum: chosen here, or several colours set elsewhere.</summary>
    private bool IsPainting()
    {
        if (Device.Source is not StaticSource)
        {
            return false;
        }
        return Session.Active || StaticKeyColours() is { } look && look.Values.Distinct(StringComparer.OrdinalIgnoreCase).Count() > 1;
    }

    /// <summary>Start painting: the painted look from before, else the colour the keyboard has now on every key.</summary>
    private void ChoosePainting()
    {
        var session = Session;
        session.Active = true;
        if (session.Look is { } look && !KeyPainting.Same(look, StaticKeyColours()))
        {
            Remember();
            SendAsync(look, "Painted keys are back").SafeFireAndForget("RestoreKeys");
        }
        else if (Device.Source is not StaticSource)
        {
            Remember();
            var hex = BaseColour(Device.Source);
            SendAsync(AllKeys(hex), null).SafeFireAndForget("StartPainting");
        }
        App.Shell.Announce("Choose keys on the keyboard, then a colour");
    }

    private Dictionary<string, string> AllKeys(string hex) =>
        _keys!.Keys.ToDictionary(id => id, _ => hex.ToLowerInvariant(), StringComparer.Ordinal);

    private List<FrameworkElement> PaintRows()
    {
        var keyView = _keyView!;
        _quick.Clear();
        var available = keyView.AvailableKeys;
        var tiles = new List<FrameworkElement>();
        foreach (var (name, contains) in KeyboardLayouts.Groups)
        {
            var ids = available.Where(contains).ToHashSet(StringComparer.Ordinal);
            if (ids.Count == 0)
            {
                continue;
            }
            var chip = new ToggleButton { Content = name, HorizontalAlignment = HorizontalAlignment.Stretch };
            AutomationProperties.SetName(chip, name == "All" ? "Choose all keys" : $"Choose {name.ToLowerInvariant()}");
            chip.Click += (_, _) =>
            {
                if (ids.SetEquals(keyView.Selection))
                {
                    keyView.ClearSelection();
                }
                else
                {
                    keyView.Select(ids);
                }
                App.Shell.Announce(ChosenWords());
            };
            _quick.Add((chip, ids));
            tiles.Add(chip);
        }
        var clear = new Button { Content = "Clear", HorizontalAlignment = HorizontalAlignment.Stretch };
        AutomationProperties.SetName(clear, "Clear the chosen keys");
        clear.Click += (_, _) =>
        {
            keyView.ClearSelection();
            App.Shell.Announce("No keys chosen");
        };
        tiles.Add(clear);
        var grid = new Grid { ColumnSpacing = 8, RowSpacing = 8, Margin = new Thickness(0, 4, 0, 0) };
        UiFactory.LayTiles(grid, tiles, w => w >= 760 ? tiles.Count : w >= 420 ? (tiles.Count + 1) / 2 : 3, 760);
        _chooseRow = new SettingsRow
        {
            Header = "Choose keys",
            Content = grid,
            ContentAlignment = CommunityToolkit.WinUI.Controls.ContentAlignment.Vertical,
            HorizontalContentAlignment = HorizontalAlignment.Stretch,
        };
        AutomationProperties.SetName(grid, "Quick selections");

        _paintSwatches = new ColourSwatches();
        _paintSwatches.Picked += (_, hex) => PaintAsync(hex).SafeFireAndForget("PaintKeys");
        _paintRow = new SettingsRow { Header = "Paint with", Content = _paintSwatches };
        AutomationProperties.SetName(_paintSwatches, "Paint with");

        _byColour = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 4 };
        AutomationProperties.SetName(_byColour, "Choose keys by colour");
        _byColourSignature = "";
        _byColourRow = new SettingsRow { Header = "Choose by colour", Description = "Every key of one colour", Content = _byColour };

        _undo = new Button { Content = "Undo", MinWidth = 96 };
        _undo.Click += (_, _) => UndoAsync().SafeFireAndForget("UndoKeys");
        _undoRow = new SettingsRow { Header = "Undo", Content = _undo };

        UpdatePaintRows();
        return [_chooseRow, _paintRow, _byColourRow, _undoRow];
    }

    // ------------------------------------------------------------------ selection

    private string ChosenWords()
    {
        var chosen = _keyView?.Selection ?? [];
        return chosen.Count switch
        {
            0 => "No keys chosen",
            1 => $"{KeyboardLayouts.SpokenName(chosen.First())} chosen",
            _ when chosen.Count >= _keyView!.AvailableKeys.Count => "All keys chosen",
            var n => $"{n} keys chosen",
        };
    }

    private void OnKeySelectionChanged()
    {
        if (_keyView is null)
        {
            return;
        }
        foreach (var (chip, ids) in _quick)
        {
            chip.IsChecked = ids.SetEquals(_keyView.Selection);
        }
        UpdatePaintRows();
    }

    /// <summary>The rows say what a colour paints now and which colour the chosen keys share.</summary>
    private void UpdatePaintRows()
    {
        if (_keyView is null || _chooseRow is null || _paintRow is null || _paintSwatches is null)
        {
            return;
        }
        var chosen = _keyView.Selection;
        _chooseRow.Description = chosen.Count == 0
            ? "Click or drag across keys on the keyboard, or pick a group"
            : $"{ChosenWords()}. Click a key again to leave it out.";
        _paintRow.Description = chosen.Count == 0 ? "Paints every key" : "Paints the chosen keys";

        var colours = StaticKeyColours();
        string? shared = null;
        if (colours is not null)
        {
            var ids = chosen.Count > 0 ? chosen : (IEnumerable<string>)colours.Keys;
            var distinct = ids.Select(id => colours.GetValueOrDefault(id)).Distinct(StringComparer.OrdinalIgnoreCase).ToList();
            shared = distinct.Count == 1 ? distinct[0] : null;
        }
        _paintSwatches.Current = shared;
        UpdateByColour(colours);
        if (_undo is not null && _undoRow is not null)
        {
            var can = Session.History.CanUndo && !_busy;
            _undo.IsEnabled = can;
            _undoRow.Description = can ? "Goes back one step. Ctrl+Z on the keyboard does the same." : "Nothing to undo yet";
        }
    }

    /// <summary>One dot per colour on the keyboard; each chooses the keys of that colour. Hidden with one colour.</summary>
    private void UpdateByColour(Dictionary<string, string>? colours)
    {
        if (_byColour is null || _byColourRow is null || _keyView is null)
        {
            return;
        }
        var drawn = _keyView.AvailableKeys.ToHashSet(StringComparer.Ordinal);
        var groups = colours?.Where(c => drawn.Contains(c.Key)).GroupBy(c => c.Value, StringComparer.OrdinalIgnoreCase)
            .OrderByDescending(g => g.Count()).Take(10).ToList() ?? [];
        _byColourRow.Visibility = groups.Count > 1 ? Visibility.Visible : Visibility.Collapsed;
        var signature = string.Join("|", groups.Select(g => $"{g.Key}:{g.Count()}"));
        if (signature == _byColourSignature)
        {
            return;
        }
        _byColourSignature = signature;
        _byColour.Children.Clear();
        var keyView = _keyView;
        foreach (var group in groups)
        {
            var ids = group.Select(g => g.Key).ToList();
            var name = ColorNames.Describe(group.Key).ToLowerInvariant();
            var label = ids.Count == 1 ? $"Choose {KeyboardLayouts.SpokenName(ids[0])}, {name}" : $"Choose the {ids.Count} {name} keys";
            var dot = UiFactory.Swatch(label, group.Key, () =>
            {
                keyView.Select(ids);
                App.Shell.Announce(ChosenWords());
            });
            dot.Tag = null;
            _byColour.Children.Add(dot);
        }
    }

    // ------------------------------------------------------------------ painting and undo

    /// <summary>The colour of each key from the static colours, or null when the keyboard shows anything else.</summary>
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

    /// <summary>Keep what the keyboard shows now, to undo to.</summary>
    private void Remember()
    {
        if (StaticKeyColours() is { } look)
        {
            Session.History.Push((look, null));
        }
        else if (Device.Source is { } source and not OffSource)
        {
            Session.History.Push((null, source));
        }
    }

    private float SendBrightness => Device.Source is null or OffSource || Device.Brightness <= 0 ? 1f : Device.Brightness;

    private async Task PaintAsync(string hex)
    {
        if (_keys is null || _keyView is null)
        {
            return;
        }
        var before = StaticKeyColours() ?? AllKeys(BaseColour(Device.Source));
        var chosen = _keyView.Selection.ToList();
        var after = KeyPainting.Painted(before, chosen, hex, _keys.Keys);
        if (KeyPainting.Same(before, after))
        {
            return;
        }
        Remember();
        var name = ColorNames.Describe(hex).ToLowerInvariant();
        await SendAsync(after, chosen.Count switch
        {
            0 => $"Every key {name}",
            1 => $"{KeyboardLayouts.SpokenName(chosen[0])} {name}",
            var n => $"{n} keys {name}",
        });
    }

    private async Task UndoAsync()
    {
        var session = Session;
        if (_busy || !session.History.TryPop(out var step))
        {
            return;
        }
        if (step.Keys is { } look)
        {
            await SendAsync(look, "Undone");
            return;
        }
        session.Active = false;
        try
        {
            if (await MasterLights.ApplyLookAsync(App.Connection.RequireClient(), Device, step.Other, SendBrightness) is { } r)
            {
                App.Shell.ReportMutation(r, "Undo");
            }
            App.Shell.Announce("Undone");
        }
        catch (OrlumException ex)
        {
            App.Shell.ShowError("Couldn't undo", ex);
        }
        UpdatePaintRows();
    }

    /// <summary>Show a painted look on the keyboard and keep it as the look to come back to.</summary>
    private async Task SendAsync(Dictionary<string, string> look, string? spoken)
    {
        Session.Look = look;
        _busy = true;
        UpdatePaintRows();
        try
        {
            await ApplyAsync(look, SendBrightness, CancellationToken.None);
            if (spoken is not null)
            {
                App.Shell.Announce(spoken);
            }
        }
        catch (OrlumException ex)
        {
            App.Shell.ShowError("Couldn't colour the keys", ex);
        }
        finally
        {
            _busy = false;
            UpdatePaintRows();
        }
    }

    /// <summary>One colour for the whole keyboard, then each other colour on its keys.</summary>
    private async Task ApplyAsync(IReadOnlyDictionary<string, string> look, float brightness, CancellationToken ct)
    {
        if (_keys is not { } keys || look.Count == 0)
        {
            return;
        }
        var client = App.Connection.RequireClient();
        var id = Device.Id;
        var (baseColour, others) = KeyPainting.Plan(look);
        var first = await client.SetColorAsync(id, baseColour, brightness, wait: false, ct: ct);
        App.Shell.ReportMutation(first, "Colour");
        if (first.Devices.Any(d => d.Outcome == Outcome.Failed))
        {
            return;
        }
        foreach (var (hex, ids) in others)
        {
            ct.ThrowIfCancellationRequested();
            var selector = string.Join(",", ids.Where(keys.ContainsKey).Select(k => LedSelectors.Led(id, keys[k].Zone, keys[k].Led)));
            if (selector.Length > 0)
            {
                App.Shell.ReportMutation(await client.SetColorAsync(selector, hex, brightness, wait: false, ct: ct), "Key colour");
            }
        }
    }

    /// <summary>Brightness of a painted look: the same look again, brighter or dimmer.</summary>
    private Task SetBrightnessAsync(float brightness, CancellationToken ct) =>
        StaticKeyColours() is { } look ? ApplyAsync(look, brightness, ct) : Task.CompletedTask;

    /// <summary>The Lights switch keeps a painted look: it comes back key by key, not as one colour.</summary>
    private async Task SetOnAsync(bool on)
    {
        var session = Session;
        if (on && session.Active && session.Look is { } look)
        {
            await ApplyAsync(look, session.Brightness, CancellationToken.None);
            return;
        }
        await MasterLights.SetDeviceOnAsync(Device, on);
    }

    private static string BaseColour(Source? source) =>
        source is EffectSource e && e.Params.TryGetValue("color", out var c) && c.ValueKind == System.Text.Json.JsonValueKind.String
            && c.GetString() is { } hex && ColorUtil.TryParseHex(hex, out _, out _, out _)
            ? hex
            : source is StaticSource { Colors: [var first, ..] } ? first : FallbackBase;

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

    /// <summary>The drawing can be painted while "Paint each key" is on; the rows follow the keyboard's look.</summary>
    public override void UpdateLook()
    {
        if (_keyView is null)
        {
            return;
        }
        var painting = IsPainting();
        if (painting && StaticKeyColours() is { } look && !_busy)
        {
            Session.Look = look;
            Session.Brightness = SendBrightness;
        }
        _keyView.IsPaintable = painting;
        OnKeySelectionChanged();
    }

    protected override void Dispose(bool disposing)
    {
        if (disposing && _keyView is not null)
        {
            Context.Memory.KeySelection = (Device.Id, _keyView.Selection.ToArray());
        }
        base.Dispose(disposing);
    }
}
