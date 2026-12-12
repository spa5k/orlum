// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using System.ComponentModel;
using System.Diagnostics;
using System.Text.Json;
using Lightsmith.App.Controls;
using Lightsmith.App.Services;
using Lightsmith.Client;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace Lightsmith.App.Views.Sections;

/// <summary>
/// The Lighting section of a device page (design D4, task 4.3): what the lights show now, colour, brightness, an
/// effect from <c>effects.list</c> (with a <see cref="ParamEditor"/> built from its <c>ParamSpec</c>s), the device's
/// built-in effects (hardware modes) and Off, for the whole device or one zone. Colour and brightness go through the
/// 50 ms latest-wins throttle (<see cref="LatestWinsThrottle{T}"/>, the colour throttle of design D1); other changes
/// are sent at once. Per-device outcomes that are not "applied" are reported on the page.
/// </summary>
public sealed class LightingSection : IDisposable
{
    private static readonly TimeSpan ThrottleInterval = TimeSpan.FromMilliseconds(50);
    private static readonly TimeSpan EchoGuard = TimeSpan.FromMilliseconds(600);

    private readonly DeviceItem _device;
    private readonly LatestWinsThrottle<Func<CancellationToken, Task>> _throttle;
    private readonly TextBlock _now = new() { TextWrapping = TextWrapping.Wrap };
    private readonly Slider _brightness = new() { Minimum = 0, Maximum = 100, StepFrequency = 1, Width = 240 };
    private readonly ComboBox _target = new() { MinWidth = 200 };
    private readonly ComboBox _effects = new() { MinWidth = 200, PlaceholderText = "Choose an effect" };
    private readonly ParamEditor _effectParams = new();
    private readonly ComboBox _modes = new() { MinWidth = 200, PlaceholderText = "Choose a built-in effect" };
    private string _lastHex = "#ffffff";
    private long _lastUserBrightness;
    private bool _updating;

    /// <param name="device">The device; its zones decide whether "Apply to" is offered.</param>
    /// <param name="zoneNames">Friendly zone names (catalog or the user's), keyed by daemon zone name.</param>
    public LightingSection(DeviceItem device, IReadOnlyDictionary<string, string>? zoneNames = null)
    {
        _device = device;
        AutomationProperties.SetName(_target, "Apply to");
        AutomationProperties.SetName(_effects, "Effect");
        AutomationProperties.SetName(_modes, "Built-in effect");
        _throttle = new LatestWinsThrottle<Func<CancellationToken, Task>>(ThrottleInterval, (work, ct) => work(ct), OnThrottleError);
        Element = Build(zoneNames);
        _device.PropertyChanged += OnDeviceChanged;
        SyncFromDevice();
    }

    /// <summary>The section (header and rows) to add to the page.</summary>
    public FrameworkElement Element { get; }

    /// <summary>Selector for colour and off: the device, or <c>zone:&lt;id&gt;/&lt;zone&gt;</c>.</summary>
    private string Selector => _target.SelectedItem is ComboBoxItem { Tag: string zone } ? $"zone:{_device.Id}/{zone}" : _device.Id;

    private float Brightness => (float)Math.Clamp(_brightness.Value / 100.0, 0, 1);

    private FrameworkElement Build(IReadOnlyDictionary<string, string>? zoneNames)
    {
        var noun = NavigationModel.KindNoun(_device.Kind);
        var panel = new StackPanel();
        panel.Children.Add(new SectionHeader
        {
            Title = "Lighting",
            Caption = "Choose a colour or an effect. The picture shows a preview of how it looks.",
        });
        var group = new SettingsGroup();
        AutomationProperties.SetName(group, "Lighting");

        _now.Style = (Style)Application.Current.Resources["LsBodyStrongTextStyle"];
        group.Items.Add(new SettingsRow { Header = "Now", Glyph = Glyphs.Lighting, Content = _now });

        if (_device.Zones.Count > 1)
        {
            _target.Items.Add(new ComboBoxItem { Content = $"Whole {noun}" });
            foreach (var z in _device.Zones)
            {
                var label = zoneNames?.GetValueOrDefault(z.Name) ?? z.Name;
                _target.Items.Add(new ComboBoxItem { Content = label, Tag = z.Name });
            }
            _target.SelectedIndex = 0;
            group.Items.Add(new SettingsRow
            {
                Header = "Apply to",
                Description = "Colours and Off can go to one part. Effects always use the whole device.",
                Content = _target,
            });
        }

        var swatch = ParamEditor.CreateColorSwatchButton(CurrentColorHex(), OnColorPicked);
        AutomationProperties.SetName(swatch, "Pick a colour");
        var colours = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        foreach (var (name, hex) in QuickColours)
        {
            var b = new Button
            {
                Width = 28,
                Height = 28,
                Padding = new Thickness(0),
                CornerRadius = new CornerRadius(14),
                Background = new Microsoft.UI.Xaml.Media.SolidColorBrush(Parse(hex)),
                BorderBrush = (Microsoft.UI.Xaml.Media.Brush)Application.Current.Resources["LsCardStrokeBrush"],
            };
            AutomationProperties.SetName(b, name);
            ToolTipService.SetToolTip(b, name);
            b.Click += (_, _) => OnColorPicked(hex);
            colours.Children.Add(b);
        }
        colours.Children.Add(swatch);
        group.Items.Add(new SettingsRow { Header = "Colour", Glyph = "", Content = colours });

        _brightness.ThumbToolTipValueConverter = new PercentFormatter();
        _brightness.ValueChanged += OnBrightnessChanged;
        group.Items.Add(new SettingsRow { Header = "Brightness", Glyph = "", Content = _brightness });

        if (App.Store.Effects.Count > 0 && _device.Summary.Caps.Direct)
        {
            foreach (var e in App.Store.Effects)
            {
                _effects.Items.Add(new ComboBoxItem { Content = e.Name, Tag = e });
            }
            _effects.SelectionChanged += (_, _) => OnEffectSelected();
            var apply = new Button { Content = "Use this effect", Style = (Style)Application.Current.Resources["AccentButtonStyle"] };
            apply.Click += async (_, _) => await ApplyEffectAsync();
            var effectPanel = new StackPanel { Spacing = 12 };
            effectPanel.Children.Add(_effects);
            effectPanel.Children.Add(_effectParams);
            effectPanel.Children.Add(apply);
            _effectParams.Visibility = Visibility.Collapsed;
            group.Items.Add(new SettingsRow
            {
                Header = "Effect",
                Description = "Moving light patterns made by Lightsmith.",
                Glyph = "",
                Content = effectPanel,
                StackBelowWidth = 10000,
            });
        }

        var modes = _device.Modes.Where(m => !string.Equals(m, "Direct", StringComparison.OrdinalIgnoreCase)).ToList();
        if (modes.Count > 0)
        {
            foreach (var m in modes)
            {
                _modes.Items.Add(new ComboBoxItem { Content = ParamEditor.FormatOptionLabel(m), Tag = m });
            }
            var use = new Button { Content = "Use" };
            use.Click += async (_, _) => await ApplyModeAsync();
            var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
            row.Children.Add(_modes);
            row.Children.Add(use);
            group.Items.Add(new SettingsRow
            {
                Header = "Built-in effects",
                Description = $"Effects the {noun} runs by itself.",
                Glyph = "",
                Content = row,
            });
        }

        var off = new Button { Content = "Turn off" };
        AutomationProperties.SetName(off, "Turn the lights off");
        off.Click += async (_, _) => await TurnOffAsync();
        group.Items.Add(new SettingsRow { Header = "Lights off", Glyph = Glyphs.Power, Content = off });

        panel.Children.Add(group);
        return panel;
    }

    private static readonly (string Name, string Hex)[] QuickColours =
    [
        ("Warm white", "#fff1dc"),
        ("Red", "#ff0000"),
        ("Orange", "#ff7a00"),
        ("Green", "#00d04a"),
        ("Blue", "#1f5bff"),
        ("Purple", "#8a2be2"),
    ];

    private void OnDeviceChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName is nameof(DeviceItem.Source) or nameof(DeviceItem.Brightness))
        {
            SyncFromDevice();
        }
    }

    private void SyncFromDevice()
    {
        var look = DevicePreview.Describe(_device.Source, App.Store.Effects);
        _now.Text = _device.Source is null or OffSource ? look : $"{look} · {Math.Round(_device.Brightness * 100)}% brightness";
        if (Stopwatch.GetElapsedTime(_lastUserBrightness) > EchoGuard)
        {
            _updating = true;
            _brightness.Value = Math.Round(_device.Brightness * 100);
            _updating = false;
        }
        if (_device.Source is EffectSource es && _effects.SelectedItem is not ComboBoxItem { Tag: EffectInfo })
        {
            _updating = true;
            _effects.SelectedItem = _effects.Items.OfType<ComboBoxItem>().FirstOrDefault(i => (i.Tag as EffectInfo)?.Id == es.EffectId);
            _updating = false;
            OnEffectSelected();
        }
        if (_device.Source is HardwareModeSource hm)
        {
            _modes.SelectedItem = _modes.Items.OfType<ComboBoxItem>().FirstOrDefault(i => (string?)i.Tag == hm.ModeName);
        }
    }

    private string CurrentColorHex() =>
        _device.Source is StaticSource { Colors.Count: > 0 } s ? s.Colors[0] : "#ffffff";

    private void OnColorPicked(string hex)
    {
        _lastHex = hex;
        var selector = Selector;
        var brightness = Brightness <= 0 ? 1f : Brightness;
        _throttle.Post(async ct =>
        {
            var r = await App.Connection.RequireClient().SetColorAsync(selector, hex, brightness, wait: false, ct: ct);
            App.Shell.ReportMutation(r, "Colour");
        });
    }

    private void OnBrightnessChanged(object sender, Microsoft.UI.Xaml.Controls.Primitives.RangeBaseValueChangedEventArgs e)
    {
        if (_updating)
        {
            return;
        }
        _lastUserBrightness = Stopwatch.GetTimestamp();
        var brightness = Brightness;
        var id = _device.Id;
        switch (_device.Source)
        {
            case StaticSource s:
            {
                var colour = s.Colors.Count > 0 && s.Colors.Distinct(StringComparer.OrdinalIgnoreCase).Count() == 1 ? s.Colors[0] : _lastHex;
                _throttle.Post(async ct =>
                {
                    var r = await App.Connection.RequireClient().SetColorAsync(id, colour, brightness, wait: false, ct: ct);
                    App.Shell.ReportMutation(r, "Brightness");
                });
                break;
            }
            case EffectSource ef:
            {
                var p = ef.Params.ToDictionary(kv => kv.Key, kv => (object?)kv.Value, StringComparer.Ordinal);
                _throttle.Post(async ct =>
                {
                    var r = await App.Connection.RequireClient().SetEffectAsync(id, ef.EffectId, p, brightness, wait: false, ct: ct);
                    App.Shell.ReportMutation(r, "Brightness");
                });
                break;
            }
            default:
                // Off, unmanaged or a built-in effect: brightness is used with the next colour or effect.
                break;
        }
    }

    private void OnEffectSelected()
    {
        if (_effects.SelectedItem is not ComboBoxItem { Tag: EffectInfo effect })
        {
            _effectParams.Visibility = Visibility.Collapsed;
            return;
        }
        IReadOnlyDictionary<string, JsonElement>? current = _device.Source is EffectSource es && es.EffectId == effect.Id ? es.Params : null;
        _effectParams.SetSpecs(effect.Params, current);
        _effectParams.Visibility = effect.Params.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
    }

    private async Task ApplyEffectAsync()
    {
        if (_effects.SelectedItem is not ComboBoxItem { Tag: EffectInfo effect })
        {
            return;
        }
        _throttle.CancelPending();
        try
        {
            var r = await App.Connection.RequireClient().SetEffectAsync(_device.Id, effect.Id, _effectParams.GetValues(),
                Brightness <= 0 ? 1f : Brightness);
            App.Shell.ReportMutation(r, effect.Name);
        }
        catch (LightsmithException ex)
        {
            App.Shell.ShowError($"Couldn't start {effect.Name}", ex);
        }
    }

    private async Task ApplyModeAsync()
    {
        if (_modes.SelectedItem is not ComboBoxItem { Tag: string mode })
        {
            return;
        }
        _throttle.CancelPending();
        try
        {
            var r = await App.Connection.RequireClient().SetModeAsync(_device.Id, mode);
            App.Shell.ReportMutation(r, ParamEditor.FormatOptionLabel(mode));
        }
        catch (LightsmithException ex)
        {
            App.Shell.ShowError("Couldn't start the built-in effect", ex);
        }
    }

    private async Task TurnOffAsync()
    {
        _throttle.CancelPending();
        try
        {
            var r = await App.Connection.RequireClient().OffAsync(Selector);
            App.Shell.ReportMutation(r, "Turn off");
        }
        catch (LightsmithException ex)
        {
            App.Shell.ShowError("Couldn't turn the lights off", ex);
        }
    }

    private void OnThrottleError(Exception ex)
    {
        if (ex is LightsmithException le)
        {
            App.Shell.ShowError("Couldn't change the lights", le);
        }
    }

    private static Windows.UI.Color Parse(string hex) =>
        ColorUtil.TryParseHex(hex, out var r, out var g, out var b) ? Windows.UI.Color.FromArgb(255, r, g, b) : Microsoft.UI.Colors.White;

    public void Dispose()
    {
        _device.PropertyChanged -= OnDeviceChanged;
        _throttle.Dispose();
    }

    private sealed partial class PercentFormatter : Microsoft.UI.Xaml.Data.IValueConverter
    {
        public object Convert(object value, Type targetType, object parameter, string language) => $"{value:0}%";

        public object ConvertBack(object value, Type targetType, object parameter, string language) => throw new NotSupportedException();
    }
}
