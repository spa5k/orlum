// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Services;
using Orlum.Client;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;

namespace Orlum.App.Controls;

/// <summary>
/// The top of a device's page, like the top of Windows Settings' System page: a small picture, what the device is and
/// who made it, and up to three facts (how it is connected, its battery, what its lights do), each said once on the
/// page. The facts move under the picture on narrow windows.
/// </summary>
public sealed partial class DeviceHeader : UserControl
{
    private const double NarrowWidth = 720;

    private readonly TextBlock _title = new() { TextWrapping = TextWrapping.Wrap, FontSize = 20, FontWeight = Microsoft.UI.Text.FontWeights.SemiBold };
    private readonly TextBlock _maker = UiFactory.Caption();
    private readonly StackPanel _facts = new() { Orientation = Orientation.Horizontal, Spacing = 28, VerticalAlignment = VerticalAlignment.Center };
    private readonly Dictionary<string, Fact> _shown = new(StringComparer.Ordinal);

    public DeviceHeader()
    {
        IsTabStop = false;
        Art = new DeviceArt { ArtHeight = 76, ShowCallouts = false, ShowConnectors = false, VerticalAlignment = VerticalAlignment.Center, MaxWidth = 170 };
        AutomationProperties.SetAccessibilityView(Art, AccessibilityView.Raw);
        ThemeBrushes.Bind(_title, TextBlock.ForegroundProperty, Res.Brush.TextPrimary);
        var words = new StackPanel { VerticalAlignment = VerticalAlignment.Center, Spacing = 2 };
        words.Children.Add(_title);
        words.Children.Add(_maker);

        var grid = new Grid { ColumnSpacing = 20, RowSpacing = 12, Margin = new Thickness(0, 0, 0, 20) };
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        grid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        grid.Children.Add(Art);
        Grid.SetColumn(words, 1);
        grid.Children.Add(words);
        grid.Children.Add(_facts);
        grid.SizeChanged += (_, e) => Arrange(e.NewSize.Width);
        // Without the picture the words start at the edge, not after an empty column.
        Art.RegisterPropertyChangedCallback(VisibilityProperty, (_, _) =>
        {
            var shown = Art.Visibility == Visibility.Visible;
            Grid.SetColumn(words, shown ? 1 : 0);
            Grid.SetColumnSpan(words, shown ? 1 : 2);
        });
        Arrange(1000);
        Content = grid;
    }

    /// <summary>The small picture; hide it when the page draws the device large.</summary>
    public DeviceArt Art { get; }

    /// <summary>What the device is ("Keyboard").</summary>
    public string Title { get => _title.Text; set => _title.Text = value; }

    /// <summary>Show the battery fact; false when the page leads with the battery itself.</summary>
    public bool ShowBattery { get; set; } = true;

    /// <summary>Who made it, or another short line; hidden when null.</summary>
    public string? Caption
    {
        get => _maker.Text;
        set
        {
            _maker.Text = value ?? "";
            _maker.Visibility = string.IsNullOrEmpty(value) ? Visibility.Collapsed : Visibility.Visible;
        }
    }

    /// <summary>
    /// Show or update a fact: an icon, its name and its value ("Battery", "82%"). Facts keep the order they were first
    /// set in; a null <paramref name="value"/> removes it.
    /// </summary>
    public void SetFact(string key, string glyph, string title, string? value, StatusKind kind = StatusKind.Neutral)
    {
        if (value is null)
        {
            if (_shown.Remove(key, out var gone))
            {
                _facts.Children.Remove(gone.Element);
            }
            return;
        }
        if (!_shown.TryGetValue(key, out var fact))
        {
            fact = new Fact();
            _shown[key] = fact;
            _facts.Children.Add(fact.Element);
        }
        fact.Set(glyph, title, value, kind);
    }

    /// <summary>Connection, battery and lights from the device's live state.</summary>
    public void Update(DeviceItem device)
    {
        var id = device.Id;
        var status = device.Status;
        var linkDown = App.Properties.GetEntry(id, PropertyIds.ConnectionLink)?.EnumValue == DeviceWording.LinkDown;
        var connection = App.Properties.GetEntry(id, PropertyIds.ConnectionType);
        var (title, value) = status != DeviceStatus.Ok ? ("Status", DeviceNotice.StatusWords(status, device.Kind, id))
            : linkDown ? (DeviceWording.OffWords(device.Kind), "Receiver connected")
            : ("Connected", connection is { HasValue: true } ? connection.DisplayValue : "Ready to use");
        SetFact("status", status != DeviceStatus.Ok ? Glyphs.Warning : linkDown ? Glyphs.Power : "", title, value,
            linkDown ? StatusKind.Neutral : DeviceNotice.StatusKindFor(status));

        var battery = App.Properties.GetEntry(id, PropertyIds.BatteryLevel);
        var charging = App.Properties.GetEntry(id, PropertyIds.BatteryCharging)?.BoolValue == true;
        SetFact("battery", BatteryGlyph(battery?.NumberValue, charging), "Battery",
            battery is null || !ShowBattery ? null : battery.Reading is { } reading ? reading + (charging ? ", charging" : "") : "Not known yet",
            battery?.NumberValue is < 15 && !charging ? StatusKind.Warning : StatusKind.Neutral);

        SetFact("lights", Glyphs.Lighting, "Lights",
            device.Zones.Count == 0 || status != DeviceStatus.Ok ? null : DevicePreview.Describe(device.Source, App.Store.Effects));
    }

    /// <summary>The battery icon that matches the level (Segoe Fluent Icons has one per ten percent).</summary>
    public static string BatteryGlyph(double? level, bool charging)
    {
        if (level is not { } v)
        {
            return Glyphs.Battery;
        }
        var step = (int)Math.Clamp(Math.Round(v / 10), 0, 10);
        return charging
            ? step == 10 ? "" : ((char)(0xE85A + step)).ToString()
            : step == 10 ? Glyphs.Battery : ((char)(0xE850 + step)).ToString();
    }

    private void Arrange(double width)
    {
        var narrow = width < NarrowWidth;
        Grid.SetColumn(_facts, narrow ? 0 : 2);
        Grid.SetColumnSpan(_facts, narrow ? 3 : 1);
        Grid.SetRow(_facts, narrow ? 1 : 0);
    }

    private sealed class Fact
    {
        private readonly FontIcon _icon = new() { FontSize = 20, VerticalAlignment = VerticalAlignment.Center };
        private readonly TextBlock _title = new() { Style = UiFactory.S(Res.TextStyle.BodyStrong), TextWrapping = TextWrapping.NoWrap };
        private readonly TextBlock _value = UiFactory.Caption();
        private StatusKind _kind = StatusKind.Neutral;

        public Fact()
        {
            _value.MaxWidth = 200;
            _value.TextWrapping = TextWrapping.NoWrap;
            _value.TextTrimming = TextTrimming.CharacterEllipsis;
            var words = new StackPanel();
            words.Children.Add(_title);
            words.Children.Add(_value);
            var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 12 };
            row.Children.Add(_icon);
            row.Children.Add(words);
            AutomationProperties.SetAccessibilityView(_icon, AccessibilityView.Raw);
            _icon.Loaded += (_, _) => Paint();
            _icon.ActualThemeChanged += (_, _) => Paint();
            Element = row;
        }

        public FrameworkElement Element { get; }

        public void Set(string glyph, string title, string value, StatusKind kind)
        {
            _icon.Glyph = glyph;
            _title.Text = title;
            _value.Text = value;
            ToolTipService.SetToolTip(Element, value);
            _kind = kind;
            Paint();
        }

        private void Paint() => _icon.Foreground = ThemeBrushes.Resolve(_icon, _kind switch
        {
            StatusKind.Good => Res.Brush.Good,
            StatusKind.Warning => Res.Brush.Warn,
            StatusKind.Bad => Res.Brush.Bad,
            _ => Res.Brush.TextSecondary,
        });
    }
}
