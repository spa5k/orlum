// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Microsoft.UI;
using Microsoft.UI.Input;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using Windows.Foundation;
using Windows.System;
using Windows.UI;

namespace Lightsmith.Samples.Pages;

/// <summary>
/// Keyboard: a neutral drawing with two jobs. "Keys" changes what a key does; "Lighting" shows a thin
/// bar of light under each key and lets you select keys and paint them.
/// </summary>
public sealed partial class KeyboardPage : Page
{
    private sealed class Key
    {
        public string Id = "", Label = "";
        public double X, Y, W = 1, H = 1;
        public Color Base;
        public string? Remap;
        public double Press;
        public Border Cap = null!;
        public SolidColorBrush Fill = null!, Light = null!;
        public Rectangle Bar = null!;
        public Ellipse Dot = null!;
        public double Cx => X + W / 2;
        public double Cy => Y + H / 2;
        public string Name => Label.Length > 0 ? Label : "Space";
    }

    private const double U = 36;

    private static readonly Dictionary<string, int[]> VkById = new()
    {
        ["Esc"] = [27], ["PrtSc"] = [44], ["ScrLk"] = [145], ["Pause"] = [19], ["`"] = [192], ["-"] = [189], ["="] = [187],
        ["Back"] = [8], ["Ins"] = [45], ["Home"] = [36], ["PgUp"] = [33], ["Num"] = [144], ["N/"] = [111], ["N*"] = [106],
        ["N-"] = [109], ["Tab"] = [9], ["["] = [219], ["]"] = [221], ["\\"] = [220], ["Del"] = [46], ["End"] = [35],
        ["PgDn"] = [34], ["N+"] = [107], ["Caps"] = [20], [";"] = [186], ["'"] = [222], ["Enter"] = [13],
        ["LShift"] = [16, 160], ["RShift"] = [161], [","] = [188], ["."] = [190], ["/"] = [191], ["Up"] = [38],
        ["LCtrl"] = [17, 162], ["Win"] = [91, 92], ["LAlt"] = [18, 164], ["Space"] = [32], ["RAlt"] = [165], ["Menu"] = [93],
        ["RCtrl"] = [163], ["Left"] = [37], ["Down"] = [40], ["Right"] = [39], ["N."] = [110],
    };

    private static readonly string[] Remaps =
        ["Play or pause", "Next song", "Volume up", "Volume down", "Mute sound", "Copy", "Paste", "Open the calculator", "Take a screenshot", "Do nothing"];

    private static readonly (string name, string help)[] Modes =
    [
        ("Static", "Each key keeps the color you give it."),
        ("Wave", "Colors roll slowly across the keyboard."),
        ("Reactive", "Keys light up as you type. Try your keyboard."),
        ("Breathing", "Your colors fade gently in and out."),
    ];

    private readonly List<Key> _keys = [];
    private readonly Dictionary<int, Key> _byVk = [];
    private readonly HashSet<Key> _selected = [];
    private readonly List<(double x, double y, double t0)> _ripples = [];
    private readonly Canvas _board = new();
    private readonly Rectangle _band = new() { StrokeThickness = 1, Visibility = Visibility.Collapsed, IsHitTestVisible = false, RadiusX = 3, RadiusY = 3 };
    private readonly TextBlock _hint = Ui.Text("", 12, Pal.Text3);
    private readonly DropDownButton _selectMenu = new() { Content = "Select" };
    private readonly StackPanel _keysPanel = new(), _lightPanel = new(), _changedPanel = new();
    private readonly Grid _under = new() { Margin = new Thickness(4, 12, 0, 0), MinHeight = 32 };
    private readonly Group _changed = new();
    private readonly Color _capColor = Pal.ArtTop, _capDown = Pal.ArtDetail;
    private SettingRow _keyRow = null!, _modeRow = null!, _colorRow = null!, _speedRow = null!;
    private ComboBox _remap = null!;
    private Segmented _mode = null!;
    private Slider _brightness = null!, _speed = null!;
    private ColorWell _well = null!;
    private Color _paint = Rgb.Parse("0A84FF");
    private bool _lighting, _pressed, _dragging, _sync = true, _wasAnimating;
    private Point _dragStart;
    private HashSet<Key> _beforeDrag = [];
    private string? _lastProfile;

    public KeyboardPage()
    {
        InitializeComponent();

        var view = new Segmented(["Keys", "Lighting"], 0, 88);
        view.Changed += i => SetView(i == 1);
        Root.Children.Add(Ui.Title("Keyboard", "Mechanical keyboard, connected by USB", out _, view));

        BuildBoard();
        BuildKeysPanel();
        BuildLightPanel();
        UpdateSelection();
        PreviewKeyDown += OnPreviewKey;

        Loaded += (_, _) =>
        {
            AppState.Changed += Sync;
            Sync();
            if (App.StartPage == "keyboard" && App.StartTab > 0)
            {
                bool demo = App.StartTab > 1;
                App.StartTab = 0;
                view.Select(1);
                SetView(true);
                if (demo)
                {
                    // For screenshots: show a selection and a painted cluster.
                    SetMode(0);
                    foreach (var k in _keys.Where(k => k.Id is "W" or "A" or "S" or "D")) { k.Base = Rgb.Parse("FF9F0A"); _selected.Add(k); }
                    UpdateSelection();
                }
            }
            Ui.StartScroll(Scroller);
        };
        Unloaded += (_, _) => AppState.Changed -= Sync;
        _ = new Ticker(this, Tick);
    }

    // ---------- Building ----------

    private void BuildBoard()
    {
        _board.Width = KeyLayout.Cols * U;
        _board.Height = KeyLayout.Rows * U;
        _board.Background = new SolidColorBrush(Colors.Transparent);
        var edge = Pal.B(Pal.ArtStroke, Pal.Dark ? (byte)70 : (byte)200);
        foreach (var k in KeyLayout.Keys())
        {
            var key = new Key { Id = k.id, Label = k.label, X = k.x, Y = k.y, W = k.w, H = k.h, Base = AppState.Keyboard.Primary };
            key.Fill = new SolidColorBrush(_capColor);
            key.Light = new SolidColorBrush(Rgb.Unlit);
            _keys.Add(key);
            foreach (int vk in VksFor(k.id)) _byVk[vk] = key;

            key.Bar = new Rectangle
            {
                Height = 3,
                RadiusX = 1.5,
                RadiusY = 1.5,
                Fill = key.Light,
                VerticalAlignment = VerticalAlignment.Bottom,
                Margin = new Thickness(6, 0, 6, 4),
                Visibility = Visibility.Collapsed,
            };
            key.Dot = new Ellipse
            {
                Width = 5,
                Height = 5,
                Fill = Pal.B(Pal.Accent),
                HorizontalAlignment = HorizontalAlignment.Right,
                VerticalAlignment = VerticalAlignment.Top,
                Margin = new Thickness(0, 4, 4, 0),
                Visibility = Visibility.Collapsed,
            };
            var inner = new Grid();
            inner.Children.Add(new TextBlock
            {
                Text = key.Label,
                FontSize = key.Label.Length > 5 ? 9 : key.Label.Length > 1 ? 10 : 12,
                Foreground = Pal.B(Pal.Text2),
                HorizontalAlignment = HorizontalAlignment.Center,
                VerticalAlignment = VerticalAlignment.Center,
                Margin = new Thickness(0, 0, 0, 2),
            });
            inner.Children.Add(key.Bar);
            inner.Children.Add(key.Dot);
            key.Cap = new Border
            {
                Width = key.W * U - 4,
                Height = key.H * U - 4,
                CornerRadius = new CornerRadius(5),
                Background = key.Fill,
                BorderBrush = edge,
                BorderThickness = new Thickness(1.5),
                Child = inner,
                Tag = edge,
            };
            Canvas.SetLeft(key.Cap, key.X * U + 2);
            Canvas.SetTop(key.Cap, key.Y * U + 2);
            _board.Children.Add(key.Cap);
        }
        _band.Stroke = Pal.B(Pal.Accent);
        _band.Fill = Pal.B(Pal.Accent, 0x22);
        _board.Children.Add(_band);

        _board.PointerPressed += OnBoardPressed;
        _board.PointerMoved += OnBoardMoved;
        _board.PointerReleased += OnBoardReleased;
        _board.PointerCaptureLost += (_, _) => { _pressed = false; _dragging = false; _band.Visibility = Visibility.Collapsed; };

        var chassis = new Border
        {
            Background = Pal.B(Pal.ArtBottom),
            BorderBrush = Pal.B(Pal.ArtStroke, Pal.Dark ? (byte)110 : (byte)255),
            BorderThickness = new Thickness(1),
            CornerRadius = new CornerRadius(14),
            Padding = new Thickness(12),
            Child = _board,
        };
        Root.Children.Add(new Viewbox { Child = chassis, Stretch = Stretch.Uniform, StretchDirection = StretchDirection.DownOnly });

        _under.Children.Add(_hint);
        _selectMenu.HorizontalAlignment = HorizontalAlignment.Right;
        var menu = new MenuFlyout();
        void AddItem(string name, Func<Key, bool> pick)
        {
            var item = new MenuFlyoutItem { Text = name };
            item.Click += (_, _) =>
            {
                _selected.Clear();
                foreach (var k in _keys.Where(pick)) _selected.Add(k);
                UpdateSelection();
            };
            menu.Items.Add(item);
        }
        AddItem("All keys", _ => true);
        AddItem("Letters", k => k.Id.Length == 1 && char.IsLetter(k.Id[0]));
        AddItem("W A S D", k => k.Id is "W" or "A" or "S" or "D");
        AddItem("Arrows", k => k.Id is "Up" or "Down" or "Left" or "Right");
        AddItem("Number pad", k => k.X >= 18.5 && k.Y >= 1);
        menu.Items.Add(new MenuFlyoutSeparator());
        AddItem("None", _ => false);
        _selectMenu.Flyout = menu;
        _under.Children.Add(_selectMenu);
        Root.Children.Add(_under);
    }

    private static IEnumerable<int> VksFor(string id)
    {
        if (VkById.TryGetValue(id, out var list)) return list;
        if (id.Length == 1 && char.IsLetterOrDigit(id[0])) return [char.ToUpperInvariant(id[0])];
        if (id.Length >= 2 && id[0] == 'F' && int.TryParse(id[1..], out int f)) return [111 + f];
        if (id.Length == 2 && id[0] == 'N' && char.IsDigit(id[1])) return [96 + (id[1] - '0')];
        return [];
    }

    private void BuildKeysPanel()
    {
        _remap = new ComboBox { MinWidth = 200, Visibility = Visibility.Collapsed };
        _remap.Items.Add("Its normal job");
        foreach (var r in Remaps) _remap.Items.Add(r);
        _remap.SelectionChanged += (_, _) =>
        {
            if (_sync || _selected.Count != 1 || _remap.SelectedIndex < 0) return;
            _selected.First().Remap = _remap.SelectedIndex == 0 ? null : Remaps[_remap.SelectedIndex - 1];
            UpdateChanged();
        };
        _keyRow = new SettingRow("No key selected", _remap, "Click a key to change what it does.");
        _keysPanel.Margin = new Thickness(0, 16, 0, 0);
        _keysPanel.Children.Add(new Group(_keyRow));

        _changedPanel.Children.Add(Ui.Section("Changed keys"));
        _changedPanel.Children.Add(_changed);
        _changedPanel.Visibility = Visibility.Collapsed;
        _keysPanel.Children.Add(_changedPanel);
        Root.Children.Add(_keysPanel);
    }

    private void BuildLightPanel()
    {
        _mode = new Segmented([.. Modes.Select(m => m.name)], AppState.KeyboardMode, 88);
        _mode.Changed += SetMode;
        _modeRow = new SettingRow("Effect", _mode, "");

        var swatches = new SwatchRow(20, 8);
        swatches.Picked += Paint;
        _well = new ColorWell(() => _paint, Paint);
        var colors = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 12 };
        colors.Children.Add(swatches);
        colors.Children.Add(_well);
        _colorRow = new SettingRow("Color", colors, "");

        _brightness = Ui.Slider(0, 100, 100, v => { if (!_sync) AppState.Keyboard.Brightness = v / 100; });
        _speed = Ui.Slider(0, 100, 50, v => { if (!_sync) AppState.Keyboard.Speed = v / 100; });
        _speedRow = new SettingRow("Speed", _speed);

        _lightPanel.Margin = new Thickness(0, 12, 0, 0);
        _lightPanel.Children.Add(new Group(_modeRow, _colorRow, new SettingRow("Brightness", _brightness), _speedRow));
        _lightPanel.Visibility = Visibility.Collapsed;
        Root.Children.Add(_lightPanel);
    }

    // ---------- Views ----------

    private void SetView(bool lighting)
    {
        _lighting = lighting;
        _keysPanel.Visibility = lighting ? Visibility.Collapsed : Visibility.Visible;
        _lightPanel.Visibility = lighting ? Visibility.Visible : Visibility.Collapsed;
        foreach (var k in _keys) k.Bar.Visibility = lighting ? Visibility.Visible : Visibility.Collapsed;
        _selected.Clear();
        UpdateSelection();
        UpdateChanged();
    }

    private void SetMode(int mode)
    {
        AppState.KeyboardMode = mode;
        AppState.Keyboard.Effect = mode switch { 1 => Fx.RainbowWave, 3 => Fx.Breathing, _ => Fx.Static };
        Sync();
    }

    private void Paint(Color c)
    {
        _paint = c;
        _well.Refresh();
        foreach (var k in _selected.Count > 0 ? (IEnumerable<Key>)_selected : _keys) k.Base = c;
        if (_selected.Count == 0) AppState.Keyboard.Primary = c;
        if (AppState.KeyboardMode == 1) SetMode(0);
    }

    private void UpdateSelection()
    {
        var accent = Pal.B(Pal.Accent);
        foreach (var k in _keys) k.Cap.BorderBrush = _selected.Contains(k) ? accent : (Brush)k.Cap.Tag;

        if (_lighting)
        {
            _hint.Text = "Click a key, or drag across several. Hold Ctrl to add more.";
            _under.Visibility = Visibility.Visible;
            _colorRow.SetNote(_selected.Count switch
            {
                0 => "Applies to all keys",
                1 => $"Applies to {_selected.First().Name}",
                _ => $"Applies to {_selected.Count} selected keys",
            });
            return;
        }

        _under.Visibility = Visibility.Collapsed;
        _sync = true;
        if (_selected.Count == 1)
        {
            var k = _selected.First();
            _keyRow.Label.Text = k.Name;
            _keyRow.SetNote(k.Remap is null ? "Does its normal job." : "Changed.");
            _remap.Visibility = Visibility.Visible;
            _remap.SelectedIndex = k.Remap is null ? 0 : Array.IndexOf(Remaps, k.Remap) + 1;
        }
        else
        {
            _keyRow.Label.Text = "No key selected";
            _keyRow.SetNote("Click a key to change what it does.");
            _remap.Visibility = Visibility.Collapsed;
        }
        _sync = false;
    }

    private void UpdateChanged()
    {
        foreach (var k in _keys) k.Dot.Visibility = !_lighting && k.Remap is not null ? Visibility.Visible : Visibility.Collapsed;
        _changed.Clear();
        foreach (var k in _keys.Where(k => k.Remap is not null))
        {
            var undo = new Button { Content = "Undo" };
            var key = k;
            undo.Click += (_, _) =>
            {
                key.Remap = null;
                UpdateChanged();
                UpdateSelection();
            };
            _changed.Add(new SettingRow(k.Name, undo, k.Remap));
        }
        _changedPanel.Visibility = _keys.Any(k => k.Remap is not null) ? Visibility.Visible : Visibility.Collapsed;
        if (!_lighting && _selected.Count == 1) _keyRow.SetNote(_selected.First().Remap is null ? "Does its normal job." : "Changed.");
    }

    private void Sync()
    {
        if (_lastProfile != AppState.Profile)
        {
            _lastProfile = AppState.Profile;
            foreach (var k in _keys) k.Base = AppState.Keyboard.Primary;
            _paint = AppState.Keyboard.Primary;
        }
        _sync = true;
        int mode = AppState.KeyboardMode;
        _mode.Select(mode);
        _modeRow.SetNote(Modes[mode].help);
        _colorRow.Visibility = mode == 1 ? Visibility.Collapsed : Visibility.Visible;
        _speedRow.Visibility = mode is 1 or 3 ? Visibility.Visible : Visibility.Collapsed;
        _brightness.Value = AppState.Keyboard.Brightness * 100;
        _speed.Value = AppState.Keyboard.Speed * 100;
        _well.Refresh();
        _sync = false;
    }

    // ---------- Pointer ----------

    private Key? KeyAt(Point p) => _keys.FirstOrDefault(k => p.X >= k.X * U && p.X < (k.X + k.W) * U && p.Y >= k.Y * U && p.Y < (k.Y + k.H) * U);

    private static bool Ctrl => InputKeyboardSource.GetKeyStateForCurrentThread(VirtualKey.Control).HasFlag(Windows.UI.Core.CoreVirtualKeyStates.Down);

    private void OnBoardPressed(object sender, PointerRoutedEventArgs e)
    {
        _dragStart = e.GetCurrentPoint(_board).Position;
        _pressed = true;
        _dragging = false;
        _beforeDrag = Ctrl && _lighting ? [.. _selected] : [];
        _board.CapturePointer(e.Pointer);
    }

    private void OnBoardMoved(object sender, PointerRoutedEventArgs e)
    {
        if (!_pressed || !_lighting) return;
        var p = e.GetCurrentPoint(_board).Position;
        if (!_dragging && Math.Abs(p.X - _dragStart.X) + Math.Abs(p.Y - _dragStart.Y) < 6) return;
        _dragging = true;
        double x0 = Math.Min(p.X, _dragStart.X), y0 = Math.Min(p.Y, _dragStart.Y);
        double x1 = Math.Max(p.X, _dragStart.X), y1 = Math.Max(p.Y, _dragStart.Y);
        Canvas.SetLeft(_band, x0);
        Canvas.SetTop(_band, y0);
        _band.Width = x1 - x0;
        _band.Height = y1 - y0;
        _band.Visibility = Visibility.Visible;
        _selected.Clear();
        foreach (var k in _beforeDrag) _selected.Add(k);
        foreach (var k in _keys)
        {
            if (k.X * U < x1 && (k.X + k.W) * U > x0 && k.Y * U < y1 && (k.Y + k.H) * U > y0) _selected.Add(k);
        }
        UpdateSelection();
    }

    private void OnBoardReleased(object sender, PointerRoutedEventArgs e)
    {
        if (!_pressed) return;
        _pressed = false;
        _board.ReleasePointerCapture(e.Pointer);
        _band.Visibility = Visibility.Collapsed;
        if (_dragging) { _dragging = false; return; }

        var key = KeyAt(_dragStart);
        if (_lighting && Ctrl)
        {
            if (key is not null && !_selected.Remove(key)) _selected.Add(key);
        }
        else
        {
            bool only = key is not null && _selected.Count == 1 && _selected.Contains(key);
            _selected.Clear();
            if (key is not null && !only) _selected.Add(key);
        }
        if (key is not null) Tap(key);
        UpdateSelection();
    }

    private void OnPreviewKey(object sender, KeyRoutedEventArgs e)
    {
        if (_byVk.TryGetValue((int)e.Key, out var key)) Tap(key);
    }

    /// <summary>A key was pressed, on screen or for real: dip the cap, and start a ripple of light.</summary>
    private void Tap(Key key)
    {
        key.Press = 1;
        if (_lighting && AppState.KeyboardMode == 2) _ripples.Add((key.Cx, key.Cy, Ticker.Now));
    }

    // ---------- Frame ----------

    private void Tick(double t, double dt)
    {
        // Key caps ease back up after a press.
        bool animating = false;
        foreach (var k in _keys)
        {
            if (k.Press <= 0) continue;
            k.Press = Math.Max(0, k.Press - dt * 4);
            k.Fill.Color = Rgb.Lerp(_capColor, _capDown, k.Press * 0.9);
            animating = true;
        }
        if (!animating && _wasAnimating) foreach (var k in _keys) k.Fill.Color = _capColor;
        _wasAnimating = animating;

        if (!_lighting) return;
        var fx = AppState.Keyboard;
        int mode = AppState.KeyboardMode;
        double speed = 0.2 + fx.Speed * 1.6;
        _ripples.RemoveAll(r => t - r.t0 > 1.6);
        foreach (var k in _keys)
        {
            Color c;
            if (AppState.LightsOff)
            {
                c = Rgb.Unlit;
            }
            else
            {
                switch (mode)
                {
                    case 1:
                        c = Rgb.Scale(Rgb.Hsv(k.Cx / KeyLayout.Cols * 300 - t * speed * 50, 0.85), fx.Brightness);
                        break;
                    case 2:
                        double glow = 0;
                        foreach (var (x, y, t0) in _ripples)
                        {
                            double age = t - t0, d = Math.Sqrt((k.Cx - x) * (k.Cx - x) + (k.Cy - y) * (k.Cy - y));
                            double ring = Math.Exp(-Math.Pow(d - age * 7, 2) / 1.6) * Math.Max(0, 1 - age / 1.6);
                            glow = Math.Max(glow, ring);
                        }
                        c = Rgb.Lerp(Rgb.Unlit, Rgb.Scale(k.Base, fx.Brightness), 0.12 + 0.88 * glow);
                        break;
                    case 3:
                        c = Rgb.Lerp(Rgb.Unlit, Rgb.Scale(k.Base, fx.Brightness), 0.2 + 0.8 * (0.5 + 0.5 * Math.Sin(t * speed * 2)));
                        break;
                    default:
                        c = Rgb.Lerp(Rgb.Unlit, k.Base, fx.Brightness);
                        break;
                }
            }
            if (k.Light.Color != c) k.Light.Color = c;
        }
    }
}
