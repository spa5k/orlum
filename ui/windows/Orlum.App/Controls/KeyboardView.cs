// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using Windows.Foundation;
using Windows.System;
using Windows.UI;

namespace Orlum.App.Controls;

/// <summary>
/// A drawn keyboard (add-per-key-lighting): one keycap per key of a <see cref="KeyboardForm"/>, each coloured with its
/// light's preview colour and labelled in dark or white, whichever reads better on it. Keys the device does not report
/// are drawn faint and cannot be chosen. The arrow keys move from key to key and say each key's name and colour. When
/// <see cref="IsPaintable"/> is set, keys are chosen by click, by dragging across them, or from the keyboard (Space or
/// Enter chooses, Ctrl+A chooses all, Esc clears, Ctrl+Z asks to undo); <see cref="SelectionChanged"/> reports the
/// change. The whole drawing is one tab stop with a name that says what is chosen.
/// </summary>
public sealed partial class KeyboardView : UserControl
{
    private const double U = 52;
    private const double Gap = 5;
    private const double Pad = 22;

    private sealed class KeyVisual
    {
        public required string Id;
        public required Rect Bounds;
        public required bool Available;
        public required Grid Root;
        public required Border Side;
        public required Border Top;
        public required TextBlock Legend;
        public required Border Ring;
        public required Rectangle Cursor;
        public required SolidColorBrush SideBrush;
        public required SolidColorBrush TopBrush;
        public required SolidColorBrush LegendBrush;
        public Color? Light;
        public string? Status;
    }

    private readonly Canvas _canvas = new();
    private readonly Viewbox _viewbox;
    private readonly List<KeyVisual> _keys = [];
    private readonly HashSet<string> _selection = new(StringComparer.Ordinal);
    private Border? _case;
    private Border? _shadow;
    private KeyVisual? _cursor;
    private bool _dragging;
    private bool _dragValue;
    private bool _paintable;

    public KeyboardView()
    {
        _viewbox = new Viewbox { Child = _canvas, Stretch = Stretch.Uniform, StretchDirection = StretchDirection.Both };
        Content = _viewbox;
        IsTabStop = true;
        UseSystemFocusVisuals = true;
        _canvas.PointerPressed += OnPressed;
        _canvas.PointerMoved += OnMoved;
        _canvas.PointerReleased += (_, _) => _dragging = false;
        _canvas.PointerCaptureLost += (_, _) => _dragging = false;
        ActualThemeChanged += (_, _) => Recolour();
        GotFocus += (_, _) => ShowCursor(FocusState != FocusState.Pointer);
        LostFocus += (_, _) => ShowCursor(false);
    }

    /// <summary>The selection changed (by pointer, keyboard or code).</summary>
    public event EventHandler? SelectionChanged;

    /// <summary>Text for a screen reader after a keyboard action ("W, red, chosen").</summary>
    public event EventHandler<string>? Spoken;

    /// <summary>Ctrl+Z on the drawing while keys can be painted.</summary>
    public event EventHandler? UndoRequested;

    public KeyboardForm Form { get; private set; }

    /// <summary>Key ids that are drawn and reported by the device.</summary>
    public IReadOnlyList<string> AvailableKeys => _keys.Where(k => k.Available).Select(k => k.Id).ToList();

    /// <summary>Chosen key ids.</summary>
    public IReadOnlyCollection<string> Selection => _selection;

    /// <summary>Whether keys can be chosen. When off, the drawing is a preview only and shows no selection.</summary>
    public bool IsPaintable
    {
        get => _paintable;
        set
        {
            _paintable = value;
            foreach (var k in _keys)
            {
                k.Ring.Visibility = value && _selection.Contains(k.Id) ? Visibility.Visible : Visibility.Collapsed;
                UpdateStatus(k);
            }
            UpdateName();
        }
    }

    /// <summary>
    /// Draw <paramref name="form"/>. Of a slot's alternatives ("right win|fn") the first one the device reports and
    /// that is not drawn yet is used. Keys in <paramref name="available"/> can be chosen.
    /// </summary>
    public void SetKeyboard(KeyboardForm form, IReadOnlySet<string> available)
    {
        Form = form;
        _keys.Clear();
        _canvas.Children.Clear();
        _selection.IntersectWith(available);
        var (w, h) = KeyboardLayouts.Size(form);
        var width = w * U + 2 * Pad;
        var height = h * U + 2 * Pad;
        _canvas.Width = width;
        _canvas.Height = height + 10;

        _shadow = new Border { Width = width - 8, Height = height - 4, CornerRadius = new CornerRadius(16) };
        Canvas.SetLeft(_shadow, 4);
        Canvas.SetTop(_shadow, 12);
        _case = new Border { Width = width, Height = height, CornerRadius = new CornerRadius(16), BorderThickness = new Thickness(1.5) };
        _canvas.Children.Add(_shadow);
        _canvas.Children.Add(_case);

        var used = new HashSet<string>(StringComparer.Ordinal);
        foreach (var cap in KeyboardLayouts.Layout(form))
        {
            var alternatives = cap.Ids.ToList();
            var id = alternatives.FirstOrDefault(a => available.Contains(a) && !used.Contains(a))
                ?? alternatives.FirstOrDefault(a => !used.Contains(a)) ?? alternatives[0];
            used.Add(id);
            _keys.Add(MakeKey(id, cap, available.Contains(id)));
        }
        _cursor = null;
        Recolour();
        UpdateName();
    }

    private KeyVisual MakeKey(string id, KeyCap cap, bool available)
    {
        var bounds = new Rect(Pad + cap.X * U + Gap / 2, Pad + cap.Y * U + Gap / 2, cap.W * U - Gap, cap.H * U - Gap);
        var sideBrush = new SolidColorBrush();
        var topBrush = new SolidColorBrush();
        var legendBrush = new SolidColorBrush();
        var legendText = KeyboardLayouts.Legend(id);
        var legend = new TextBlock
        {
            Text = legendText,
            Foreground = legendBrush,
            // The picture is scaled down to fit, so legends are drawn large; long words on
            // one-unit keys (Home, PgUp, ScrLk) get a smaller size so they still fit.
            FontSize = legendText.Length <= 1 ? 18 : cap.W >= 1.5 ? 15 : legendText.Length switch { <= 2 => 15, 3 => 12.5, 4 => 10.5, _ => 9.5 },
            FontWeight = Microsoft.UI.Text.FontWeights.SemiBold,
            Margin = new Thickness(cap.W >= 1.5 ? 7 : 6, 4, 2, 0),
            TextTrimming = TextTrimming.Clip,
        };
        // Screen readers find every key by its name, with its colour (and whether it is chosen) as its status.
        AutomationProperties.SetName(legend, KeyboardLayouts.SpokenName(id));
        var top = new Border { Background = topBrush, CornerRadius = new CornerRadius(6), Margin = new Thickness(3, 2, 3, 7), Child = legend };
        var side = new Border { Background = sideBrush, CornerRadius = new CornerRadius(7) };
        var ring = new Border
        {
            CornerRadius = new CornerRadius(9),
            BorderThickness = new Thickness(3),
            Margin = new Thickness(-3),
            Visibility = Visibility.Collapsed,
        };
        var cursor = new Rectangle
        {
            RadiusX = 9,
            RadiusY = 9,
            StrokeThickness = 2,
            StrokeDashArray = [2, 2],
            Margin = new Thickness(-6),
            Visibility = Visibility.Collapsed,
        };
        var root = new Grid { Width = bounds.Width, Height = bounds.Height, Opacity = available ? 1 : 0.35 };
        root.Children.Add(side);
        root.Children.Add(top);
        root.Children.Add(ring);
        root.Children.Add(cursor);
        Canvas.SetLeft(root, bounds.X);
        Canvas.SetTop(root, bounds.Y);
        _canvas.Children.Add(root);
        return new KeyVisual
        {
            Id = id, Bounds = bounds, Available = available, Root = root, Side = side, Top = top, Legend = legend,
            Ring = ring, Cursor = cursor, SideBrush = sideBrush, TopBrush = topBrush, LegendBrush = legendBrush,
        };
    }

    /// <summary>Colour each key; <paramref name="colourOf"/> returns null for a key with no light colour.</summary>
    public void SetColours(Func<string, Color?> colourOf)
    {
        foreach (var k in _keys)
        {
            k.Light = colourOf(k.Id);
        }
        Recolour();
    }

    private bool Dark => ActualTheme != ElementTheme.Light;

    private void Recolour()
    {
        var dark = Dark;
        var caseColour = dark ? C(0x2a, 0x2b, 0x30) : C(0xdf, 0xe1, 0xe5);
        var caseStroke = dark ? C(0x3d, 0x3f, 0x46) : C(0xc8, 0xcb, 0xd1);
        var shadow = dark ? C(0x14, 0x15, 0x18) : C(0xb9, 0xbc, 0xc2);
        var capTop = dark ? C(0x3b, 0x3d, 0x44) : C(0xfb, 0xfb, 0xfc);
        var capSide = dark ? C(0x24, 0x25, 0x2a) : C(0xc3, 0xc6, 0xcc);
        var text = dark ? C(0xb4, 0xb7, 0xbf) : C(0x3a, 0x3c, 0x42);
        if (_case is not null && _shadow is not null)
        {
            _case.Background = new SolidColorBrush(caseColour);
            _case.BorderBrush = new SolidColorBrush(caseStroke);
            _shadow.Background = new SolidColorBrush(shadow);
        }
        var accent = ThemeBrushes.Resolve(this, Res.Brush.Accent);
        var primary = ThemeBrushes.Resolve(this, Res.Brush.TextPrimary);
        foreach (var k in _keys)
        {
            k.Ring.BorderBrush = accent;
            k.Cursor.Stroke = primary;
            if (k.Light is { } c && Lum(c) > 0.02)
            {
                // Close to the light itself, so the picture shows what the keyboard shows.
                var top = Mix(capTop, c, 0.82);
                k.TopBrush.Color = top;
                k.SideBrush.Color = Mix(capSide, c, 0.45);
                k.LegendBrush.Color = KeyPainting.DarkInk(top.R, top.G, top.B) ? C(0x1a, 0x1a, 0x1a) : C(0xff, 0xff, 0xff);
            }
            else
            {
                k.TopBrush.Color = capTop;
                k.SideBrush.Color = capSide;
                k.LegendBrush.Color = text;
            }
            UpdateStatus(k);
        }
    }

    private void UpdateStatus(KeyVisual k)
    {
        var status = !k.Available ? "no light"
            : k.Light is { } c && Lum(c) > 0.02 ? ColorNames.Describe(c.R, c.G, c.B) : "Off";
        if (_paintable && _selection.Contains(k.Id))
        {
            status += ", chosen";
        }
        if (status != k.Status)
        {
            k.Status = status;
            AutomationProperties.SetItemStatus(k.Legend, status);
        }
    }

    private static Color C(byte r, byte g, byte b) => Color.FromArgb(255, r, g, b);

    private static Color Mix(Color a, Color b, double t) => Color.FromArgb(255,
        (byte)Math.Round(a.R + (b.R - a.R) * t), (byte)Math.Round(a.G + (b.G - a.G) * t), (byte)Math.Round(a.B + (b.B - a.B) * t));

    private static double Lum(Color c) => (0.2126 * c.R + 0.7152 * c.G + 0.0722 * c.B) / 255;

    // ------------------------------------------------------------------ selection

    /// <summary>Choose exactly these keys (keys the device does not report are ignored).</summary>
    public void Select(IEnumerable<string> ids)
    {
        _selection.Clear();
        foreach (var id in ids)
        {
            if (_keys.Any(k => k.Id == id && k.Available))
            {
                _selection.Add(id);
            }
        }
        SyncRings();
    }

    public void ClearSelection()
    {
        _selection.Clear();
        SyncRings();
    }

    private void SetSelected(KeyVisual k, bool on)
    {
        if (!k.Available || (on ? !_selection.Add(k.Id) : !_selection.Remove(k.Id)))
        {
            return;
        }
        SyncRings();
    }

    private void SyncRings()
    {
        foreach (var k in _keys)
        {
            k.Ring.Visibility = _paintable && _selection.Contains(k.Id) ? Visibility.Visible : Visibility.Collapsed;
            UpdateStatus(k);
        }
        UpdateName();
        SelectionChanged?.Invoke(this, EventArgs.Empty);
    }

    private void UpdateName()
    {
        var name = !_paintable ? "Keyboard lights"
            : _selection.Count == 0 ? "Keys to paint. None chosen"
            : _selection.Count <= 6 ? $"Keys to paint. Chosen: {string.Join(", ", _selection.Select(KeyboardLayouts.SpokenName))}"
            : $"Keys to paint. {_selection.Count} chosen";
        AutomationProperties.SetName(this, name);
        AutomationProperties.SetHelpText(this, _paintable
            ? "Arrow keys move and say each key's colour, Space chooses a key, Ctrl+A chooses all, Escape clears, Ctrl+Z undoes."
            : "Arrow keys move and say each key's colour.");
    }

    /// <summary>What a screen reader says for a key: its name, its colour now and whether it is chosen.</summary>
    private string Describe(KeyVisual k)
    {
        var colour = k.Light is { } c && Lum(c) > 0.02 ? ColorNames.Describe(c.R, c.G, c.B).ToLowerInvariant() : "no light";
        return $"{KeyboardLayouts.SpokenName(k.Id)}, {colour}{(_paintable && _selection.Contains(k.Id) ? ", chosen" : "")}";
    }

    private KeyVisual? KeyAt(Point p) => _keys.FirstOrDefault(k => k.Bounds.Contains(p));

    private void OnPressed(object sender, PointerRoutedEventArgs e)
    {
        Focus(FocusState.Pointer);
        if (!_paintable || KeyAt(e.GetCurrentPoint(_canvas).Position) is not { Available: true } k)
        {
            return;
        }
        _dragging = true;
        _dragValue = !_selection.Contains(k.Id);
        _canvas.CapturePointer(e.Pointer);
        SetSelected(k, _dragValue);
        MoveCursor(k, show: false);
        e.Handled = true;
    }

    private void OnMoved(object sender, PointerRoutedEventArgs e)
    {
        if (_dragging && KeyAt(e.GetCurrentPoint(_canvas).Position) is { Available: true } k)
        {
            SetSelected(k, _dragValue);
        }
    }

    // ------------------------------------------------------------------ keyboard

    private void ShowCursor(bool show)
    {
        if (show && _cursor is null)
        {
            _cursor = _keys.FirstOrDefault(k => k.Available && _selection.Contains(k.Id)) ?? _keys.FirstOrDefault(k => k.Available);
        }
        foreach (var k in _keys)
        {
            k.Cursor.Visibility = show && k == _cursor ? Visibility.Visible : Visibility.Collapsed;
        }
    }

    private void MoveCursor(KeyVisual k, bool show)
    {
        _cursor = k;
        ShowCursor(show);
    }

    protected override void OnKeyDown(KeyRoutedEventArgs e)
    {
        var ctrl = Microsoft.UI.Input.InputKeyboardSource.GetKeyStateForCurrentThread(VirtualKey.Control).HasFlag(Windows.UI.Core.CoreVirtualKeyStates.Down);
        if (e.Key is VirtualKey.Left or VirtualKey.Right or VirtualKey.Up or VirtualKey.Down)
        {
            if (_cursor is null || _cursor.Cursor.Visibility != Visibility.Visible)
            {
                ShowCursor(true);
                if (_cursor is not null)
                {
                    Spoken?.Invoke(this, Describe(_cursor));
                }
            }
            else if (Neighbour(_cursor, e.Key) is { } next)
            {
                MoveCursor(next, show: true);
                Spoken?.Invoke(this, Describe(next));
            }
            e.Handled = true;
            return;
        }
        if (!_paintable)
        {
            base.OnKeyDown(e);
            return;
        }
        switch (e.Key)
        {
            case VirtualKey.Space or VirtualKey.Enter when _cursor is not null:
                var on = !_selection.Contains(_cursor.Id);
                SetSelected(_cursor, on);
                Spoken?.Invoke(this, $"{KeyboardLayouts.SpokenName(_cursor.Id)}, {(on ? "chosen" : "not chosen")}");
                break;
            case VirtualKey.Z when ctrl:
                UndoRequested?.Invoke(this, EventArgs.Empty);
                break;
            case VirtualKey.A when ctrl:
                Select(AvailableKeys);
                Spoken?.Invoke(this, $"All {_selection.Count} keys chosen");
                break;
            case VirtualKey.Escape when _selection.Count > 0:
                ClearSelection();
                Spoken?.Invoke(this, "No keys chosen");
                break;
            default:
                base.OnKeyDown(e);
                return;
        }
        e.Handled = true;
    }

    /// <summary>The nearest available key in a direction, preferring keys in line with this one.</summary>
    private KeyVisual? Neighbour(KeyVisual from, VirtualKey key)
    {
        var (fx, fy) = (from.Bounds.X + from.Bounds.Width / 2, from.Bounds.Y + from.Bounds.Height / 2);
        KeyVisual? best = null;
        var bestScore = double.MaxValue;
        foreach (var k in _keys)
        {
            if (k == from || !k.Available)
            {
                continue;
            }
            var (x, y) = (k.Bounds.X + k.Bounds.Width / 2, k.Bounds.Y + k.Bounds.Height / 2);
            var (along, across) = key switch
            {
                VirtualKey.Left => (fx - x, Math.Abs(y - fy)),
                VirtualKey.Right => (x - fx, Math.Abs(y - fy)),
                VirtualKey.Up => (fy - y, Math.Abs(x - fx)),
                _ => (y - fy, Math.Abs(x - fx)),
            };
            if (along <= 1)
            {
                continue;
            }
            var score = along + across * 3;
            if (score < bestScore)
            {
                bestScore = score;
                best = k;
            }
        }
        return best;
    }
}
