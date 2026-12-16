// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Diagnostics;
using System.Globalization;
using Orlum.App.Controls;
using Orlum.App.Services;
using Orlum.Client;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;

namespace Orlum.App.Views.DevicePanels;

/// <summary>
/// The side panel the device layouts share (design sample "Mouse B+C"): the battery, the device's lights (switch,
/// quick colours, brightness, more options) and what the device is. Without the battery when the page already shows
/// it beside the picture. <see cref="Update"/> brings it up to date with the device's look.
/// </summary>
internal sealed class DeviceSidePanel : IDisposable
{
    private static readonly TimeSpan EchoGuard = TimeSpan.FromMilliseconds(600);

    private readonly DevicePanelContext _context;
    private readonly string _noun;
    private readonly LatestWinsThrottle<Func<CancellationToken, Task>>? _throttle;
    private readonly ToggleSwitch? _lights;
    private readonly TextBlock? _look;
    private readonly Slider? _brightness;
    private readonly TextBlock? _brightnessText;
    private readonly List<Button> _swatches = [];
    private bool _updating;
    private long _lastBrightness;

    /// <param name="moreLighting">"More lighting options"; no button when null.</param>
    /// <param name="battery">Show the battery (false when the page shows it beside the picture).</param>
    public DeviceSidePanel(DevicePanelContext context, Action? moreLighting, bool battery = true)
    {
        _context = context;
        var device = context.Device;
        _noun = NavigationModel.KindNoun(context.Kind);
        var noun = Capitalized(_noun);
        var panel = new StackPanel();
        var blocks = new List<FrameworkElement>();

        if (battery && App.Properties.GetEntry(device.Id, PropertyIds.BatteryLevel) is { } level)
        {
            blocks.Add(BatteryBlock(level, App.Properties.GetEntry(device.Id, PropertyIds.BatteryCharging)));
        }

        if (device.Zones.Count > 0)
        {
            _lights = new ToggleSwitch { OnContent = "", OffContent = "", MinWidth = 0, Margin = new Thickness(0, -6, -12, -6) };
            AutomationProperties.SetName(_lights, $"{noun} lights");
            _lights.Toggled += OnLightsToggled;
            _look = UiFactory.Caption();
            _look.TextWrapping = TextWrapping.Wrap;
            _look.Margin = new Thickness(0, 6, 0, 12);
            var swatches = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
            foreach (var (name, hex) in QuickColours.Standard)
            {
                var b = UiFactory.Swatch(name, hex, () => OnColour(hex, name));
                _swatches.Add(b);
                swatches.Children.Add(b);
            }
            _brightness = new Slider { Minimum = 1, Maximum = 100, StepFrequency = 1, VerticalAlignment = VerticalAlignment.Center };
            AutomationProperties.SetName(_brightness, $"{noun} brightness");
            _brightness.ValueChanged += OnBrightness;
            _brightnessText = new TextBlock { Style = UiFactory.S(Res.TextStyle.Caption), VerticalAlignment = VerticalAlignment.Center, Width = 36, TextAlignment = TextAlignment.Right };
            var bRow = UiFactory.SliderRow("Brightness", _brightness, _brightnessText);
            bRow.Margin = new Thickness(0, 10, 0, 0);
            _throttle = UiThrottle.WarnOnFailure(context.Owner.DispatcherQueue, $"Couldn't change the {_noun} lights");

            var block = new StackPanel();
            block.Children.Add(UiFactory.Heading("LIGHTS", _lights));
            block.Children.Add(_look);
            block.Children.Add(swatches);
            block.Children.Add(bRow);
            if (moreLighting is not null)
            {
                var more = new Button { Content = "More lighting options", HorizontalAlignment = HorizontalAlignment.Stretch, Margin = new Thickness(0, 12, 0, 0) };
                more.Click += (_, _) => moreLighting();
                block.Children.Add(more);
            }
            AutomationProperties.SetName(block, $"{noun} lights");
            blocks.Add(block);
        }

        blocks.Add(AboutBlock(device));

        for (var i = 0; i < blocks.Count; i++)
        {
            if (i > 0)
            {
                var line = new Border { Height = 1, Margin = new Thickness(-20, 18, -20, 18) };
                ThemeBrushes.Bind(line, Border.BackgroundProperty, Res.Brush.Divider);
                panel.Children.Add(line);
            }
            panel.Children.Add(blocks[i]);
        }
        Element = UiFactory.Surface(panel, new Thickness(20, 18, 20, 20));
        AutomationProperties.SetName(Element, battery ? "Battery and lights" : "Lights");
    }

    /// <summary>The card to put beside the main column.</summary>
    public Border Element { get; }

    private static string Capitalized(string s) => char.ToUpperInvariant(s[0]) + s[1..];

    private StackPanel BatteryBlock(PropertyEntry level, PropertyEntry? charging)
    {
        var value = new TextBlock { Style = UiFactory.S(Res.TextStyle.BodyStrong) };
        var bar = new ProgressBar { Minimum = 0, Maximum = 100, Margin = new Thickness(0, 10, 0, 0) };
        AutomationProperties.SetAccessibilityView(bar, AccessibilityView.Raw);
        var note = UiFactory.Caption();
        note.Margin = new Thickness(0, 8, 0, 0);
        var block = new StackPanel();
        block.Children.Add(UiFactory.Heading("BATTERY", value));
        block.Children.Add(bar);
        block.Children.Add(note);
        void Update()
        {
            var pct = level.NumberValue;
            var isCharging = charging?.BoolValue == true;
            value.Text = level.Reading ?? "Unknown";
            bar.Value = pct ?? 0;
            note.Text = isCharging ? "Charging" : pct is < 15 ? "Low battery. Charge it soon." : charging is not null ? "Not charging" : "";
            note.Visibility = note.Text.Length > 0 ? Visibility.Visible : Visibility.Collapsed;
            AutomationProperties.SetName(block, $"Battery {value.Text}{(isCharging ? ", charging" : "")}");
        }
        _context.Bindings.Track(level, Update);
        if (charging is not null)
        {
            _context.Bindings.Track(charging, Update);
        }
        _context.Register("battery", "Battery", block);
        return block;
    }

    private StackPanel AboutBlock(DeviceItem device)
    {
        var about = new StackPanel { Spacing = 2 };
        about.Children.Add(UiFactory.Heading("ABOUT", null));
        var lines = new List<string> { device.Name };
        var make = string.Join(" ", new[] { device.Vendor, device.Summary.Model }.Where(s => !string.IsNullOrWhiteSpace(s) && !device.Name.Contains(s!, StringComparison.OrdinalIgnoreCase)));
        if (make.Length > 0)
        {
            lines.Add(make);
        }
        if (App.Properties.GetEntry(device.Id, PropertyIds.ConnectionType) is { HasValue: true } conn)
        {
            lines.Add($"Connected by {conn.DisplayValue}");
        }
        foreach (var l in lines)
        {
            var t = UiFactory.Caption(l);
            t.TextWrapping = TextWrapping.Wrap;
            t.IsTextSelectionEnabled = true;
            about.Children.Add(t);
        }
        about.Children[1].SetValue(FrameworkElement.MarginProperty, new Thickness(0, 8, 0, 0));
        AutomationProperties.SetName(about, $"About this {_noun}");
        return about;
    }

    /// <summary>Lights switch, words, chosen colour and brightness from the device's current look.</summary>
    public void Update()
    {
        if (_lights is null || _look is null || _brightness is null || _brightnessText is null)
        {
            return;
        }
        var device = _context.Device;
        var lit = device.Source is not null and not OffSource;
        _updating = true;
        _lights.IsOn = lit;
        _lights.IsEnabled = device.Status == DeviceStatus.Ok;
        _updating = false;

        var look = DevicePreview.Describe(device.Source, App.Store.Effects);
        var scene = App.Store.ActiveProfile is { } active && App.Store.Profiles.FirstOrDefault(p => p.Name == active) is { } p
            ? $" · from the {SceneService.DisplayName(p)} scene" : "";
        _look.Text = lit ? $"{look}{scene}" : "The lights are off.";

        var current = device.Source is StaticSource { Colors.Count: > 0 } s && s.Colors.Distinct(StringComparer.OrdinalIgnoreCase).Count() == 1 ? s.Colors[0] : null;
        UiFactory.MarkSwatches(_swatches, current, _context.Owner);

        _brightness.IsEnabled = lit;
        if (Stopwatch.GetElapsedTime(_lastBrightness) > EchoGuard)
        {
            _updating = true;
            _brightness.Value = Math.Max(1, Math.Round(device.Brightness * 100));
            _updating = false;
        }
        _brightnessText.Text = string.Create(CultureInfo.CurrentCulture, $"{Math.Round(_brightness.Value)}%");
    }

    private async void OnLightsToggled(object sender, RoutedEventArgs e)
    {
        if (_updating || _lights is null)
        {
            return;
        }
        _lights.IsEnabled = false;
        try
        {
            await MasterLights.SetDeviceOnAsync(_context.Device, _lights.IsOn);
        }
        catch (Exception ex)
        {
            AppLog.Error("Side lights switch", ex);
        }
        finally
        {
            _lights.IsEnabled = true;
        }
    }

    private void OnColour(string hex, string name)
    {
        if (_throttle is null)
        {
            return;
        }
        var device = _context.Device;
        var id = device.Id;
        var brightness = device.Source is null or OffSource || device.Brightness <= 0 ? 1f : device.Brightness;
        _throttle.Post(async ct =>
        {
            var r = await App.Connection.RequireClient().SetColorAsync(id, hex, brightness, wait: false, ct: ct);
            App.Shell.ReportMutation(r, "Colour");
        });
        App.Shell.Announce($"{Capitalized(_noun)} lights {name.ToLowerInvariant()}");
    }

    private void OnBrightness(object sender, RangeBaseValueChangedEventArgs e)
    {
        if (_brightnessText is not null)
        {
            _brightnessText.Text = string.Create(CultureInfo.CurrentCulture, $"{Math.Round(e.NewValue)}%");
        }
        if (_updating || _throttle is null)
        {
            return;
        }
        _lastBrightness = Stopwatch.GetTimestamp();
        var device = _context.Device;
        var source = device.Source;
        var brightness = (float)(e.NewValue / 100);
        _throttle.Post(async ct =>
        {
            var r = await MasterLights.ApplyLookAsync(App.Connection.RequireClient(), device, source, brightness);
            if (r is not null)
            {
                App.Shell.ReportMutation(r, "Brightness");
            }
        });
    }

    public void Dispose() => _throttle?.Dispose();
}
