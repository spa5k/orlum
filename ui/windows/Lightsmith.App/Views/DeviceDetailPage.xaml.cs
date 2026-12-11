// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using System.Text.Json;
using Lightsmith.App.Controls;
using Lightsmith.App.ViewModels;
using Lightsmith.Client;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Navigation;
using Windows.UI;

namespace Lightsmith.App.Views;

/// <summary>Device detail page (task 4.2). Navigated to with the device id string: <c>App.Navigation.NavigateToDevice(id)</c>.</summary>
public sealed partial class DeviceDetailPage : Page
{
    private static readonly string[] DefaultModeColors = ["#ff0000", "#0000ff", "#00ff00", "#ffffff"];

    private bool _suppressColorEvent;
    private bool _suppressBrightnessEvent;
    private ModeInfo? _renderedMode;
    private string? _renderedEffectId;
    private bool _renderedEffectHadValues;
    private Func<ModeSettings> _readModeSettings = static () => new ModeSettings();

    public DeviceDetailPage()
    {
        InitializeComponent();
        ViewModel.ColorPickerSyncRequested += OnColorPickerSyncRequested;
        ViewModel.BrightnessSyncRequested += OnBrightnessSyncRequested;
        ViewModel.ModeParamsChanged += OnModeParamsChanged;
        ViewModel.EffectParamsChanged += OnEffectParamsChanged;
    }

    public DeviceDetailViewModel ViewModel { get; } = new();

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        _renderedMode = null;
        _renderedEffectId = null;
        _renderedEffectHadValues = false;
        if (e.Parameter is string id)
        {
            ViewModel.Load(id);
        }
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        base.OnNavigatedFrom(e);
        ViewModel.Unload();
    }

    private void OnColorPickerSyncRequested(object? sender, Color color)
    {
        _suppressColorEvent = true;
        try
        {
            MainColorPicker.Color = color;
        }
        finally
        {
            _suppressColorEvent = false;
        }
    }

    private void OnBrightnessSyncRequested(object? sender, double percent)
    {
        _suppressBrightnessEvent = true;
        try
        {
            BrightnessSlider.Value = percent;
        }
        finally
        {
            _suppressBrightnessEvent = false;
        }
    }

    private void OnMainColorChanged(ColorPicker sender, ColorChangedEventArgs args)
    {
        if (_suppressColorEvent)
        {
            return;
        }
        ViewModel.QueueColorChange(args.NewColor);
    }

    private void OnBrightnessValueChanged(object sender, RangeBaseValueChangedEventArgs e)
    {
        if (_suppressBrightnessEvent)
        {
            return;
        }
        ViewModel.QueueBrightnessChange(e.NewValue);
    }

    private void OnZoneSelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        ViewModel.OnZoneSelectionChanged();
    }

    private void OnModeSelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        ViewModel.OnSelectedModeChanged();
    }

    private void OnEffectSelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        ViewModel.OnSelectedEffectChanged();
    }

    private async void OnApplyModeClick(object sender, RoutedEventArgs e)
    {
        var settings = _readModeSettings();
        await ViewModel.ApplyHardwareModeAsync(settings);
    }

    private async void OnApplyEffectClick(object sender, RoutedEventArgs e)
    {
        var values = DeviceEffectParamEditor.GetValues();
        await ViewModel.ApplyEffectAsync(values);
    }

    private void OnEffectParamsChanged(object? sender, (EffectInfo? Effect, IReadOnlyDictionary<string, JsonElement>? Values) args)
    {
        if (args.Effect is null)
        {
            _renderedEffectId = null;
            _renderedEffectHadValues = false;
            DeviceEffectParamEditor.SetSpecs([]);
            return;
        }
        var hasValues = args.Values is not null;
        if (string.Equals(_renderedEffectId, args.Effect.Id, StringComparison.Ordinal) && (!hasValues || _renderedEffectHadValues))
        {
            return;
        }
        _renderedEffectId = args.Effect.Id;
        _renderedEffectHadValues = hasValues;
        DeviceEffectParamEditor.SetSpecs(args.Effect.Params, args.Values);
    }

    private void OnModeParamsChanged(object? sender, ModeInfo? mode)
    {
        if (ReferenceEquals(_renderedMode, mode) && mode is not null)
        {
            return;
        }
        _renderedMode = mode;
        ModeParamsPanel.Children.Clear();
        if (mode is null)
        {
            _readModeSettings = static () => new ModeSettings();
            return;
        }

        var existing = ViewModel.Device?.Source is HardwareModeSource hm
            && string.Equals(hm.ModeName, mode.Name, StringComparison.OrdinalIgnoreCase)
                ? hm.Params
                : null;

        Func<uint?>? getSpeed = null;
        Func<uint?>? getBrightness = null;
        Func<IReadOnlyList<string>?>? getColors = null;
        Func<string?>? getDirection = null;
        var hasAnyControl = false;

        var p = mode.Params;

        if (p.Speed is { } speedRange && speedRange.Start <= speedRange.End)
        {
            hasAnyControl = true;
            var initial = existing?.Speed is uint es && es >= speedRange.Start && es <= speedRange.End
                ? es
                : (speedRange.Start + speedRange.End) / 2;
            var (panel, slider) = BuildUintSlider("Speed", speedRange.Start, speedRange.End, initial);
            ModeParamsPanel.Children.Add(panel);
            getSpeed = () => (uint)Math.Round(slider.Value);
        }

        if (p.Brightness is { } brightRange && brightRange.Start <= brightRange.End)
        {
            hasAnyControl = true;
            var initial = existing?.Brightness is uint eb && eb >= brightRange.Start && eb <= brightRange.End
                ? eb
                : brightRange.End;
            var (panel, slider) = BuildUintSlider("Mode brightness", brightRange.Start, brightRange.End, initial);
            ModeParamsPanel.Children.Add(panel);
            getBrightness = () => (uint)Math.Round(slider.Value);
        }

        if (p.Colors.End > 0)
        {
            hasAnyControl = true;
            var minColors = (int)p.Colors.Start;
            var maxColors = (int)Math.Max(p.Colors.Start, p.Colors.End);
            var colors = new List<string>();
            if (existing?.Colors is { Count: > 0 } existingColors)
            {
                foreach (var c in existingColors)
                {
                    if (ColorUtil.TryParseHex(c, out var r, out var g, out var b))
                    {
                        colors.Add(ColorUtil.ToHex(r, g, b));
                    }
                }
            }
            var targetCount = Math.Max(minColors, colors.Count == 0 ? 1 : colors.Count);
            while (colors.Count < targetCount)
            {
                colors.Add(DefaultModeColors[colors.Count % DefaultModeColors.Length]);
            }
            if (colors.Count > maxColors)
            {
                colors.RemoveRange(maxColors, colors.Count - maxColors);
            }

            var group = new StackPanel { Spacing = 6 };
            group.Children.Add(new TextBlock
            {
                Text = maxColors == 1 ? "Colour" : "Colours",
                Style = TryStyle("SecondaryTextStyle"),
            });
            group.Children.Add(ParamEditor.BuildColorListEditor(colors, minColors, maxColors, static () => { }));
            ModeParamsPanel.Children.Add(group);
            getColors = () => colors.ToArray();
        }

        if (p.Directions.Count > 0)
        {
            hasAnyControl = true;
            var items = p.Directions.Select(d => new DirectionOption(d, ParamEditor.FormatOptionLabel(d))).ToList();
            var combo = new ComboBox
            {
                ItemsSource = items,
                MinWidth = 200,
                HorizontalAlignment = HorizontalAlignment.Left,
            };
            var idx = existing?.Direction is string ed
                ? items.FindIndex(i => string.Equals(i.Value, ed, StringComparison.OrdinalIgnoreCase))
                : -1;
            combo.SelectedIndex = idx >= 0 ? idx : 0;

            var group = new StackPanel { Spacing = 6 };
            group.Children.Add(new TextBlock
            {
                Text = "Direction",
                Style = TryStyle("SecondaryTextStyle"),
            });
            group.Children.Add(combo);
            ModeParamsPanel.Children.Add(group);
            getDirection = () => (combo.SelectedItem as DirectionOption)?.Value ?? p.Directions[0];
        }

        if (!hasAnyControl)
        {
            ModeParamsPanel.Children.Add(new TextBlock
            {
                Text = "This mode has no configurable parameters.",
                Style = TryStyle("SecondaryTextStyle"),
            });
        }

        _readModeSettings = () => new ModeSettings
        {
            Speed = getSpeed?.Invoke(),
            Brightness = getBrightness?.Invoke(),
            Colors = getColors?.Invoke(),
            Direction = getDirection?.Invoke(),
        };
    }

    private static (StackPanel Panel, Slider Slider) BuildUintSlider(string label, uint min, uint max, uint initial)
    {
        var panel = new StackPanel { Spacing = 4 };
        var header = new Grid();
        header.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        header.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

        var labelBlock = new TextBlock
        {
            Text = label,
            Style = TryStyle("SecondaryTextStyle"),
            VerticalAlignment = VerticalAlignment.Center,
        };
        var valueBlock = new TextBlock
        {
            Text = initial.ToString(),
            Style = TryStyle("SecondaryTextStyle"),
            VerticalAlignment = VerticalAlignment.Center,
        };
        Grid.SetColumn(labelBlock, 0);
        Grid.SetColumn(valueBlock, 1);
        header.Children.Add(labelBlock);
        header.Children.Add(valueBlock);

        var slider = new Slider
        {
            Minimum = min,
            Maximum = max,
            StepFrequency = 1,
            SmallChange = 1,
            Value = initial,
            IsThumbToolTipEnabled = false,
            HorizontalAlignment = HorizontalAlignment.Stretch,
        };
        slider.ValueChanged += (_, args) => valueBlock.Text = ((uint)Math.Round(args.NewValue)).ToString();

        panel.Children.Add(header);
        panel.Children.Add(slider);
        return (panel, slider);
    }

    private static Style? TryStyle(string key) =>
        Application.Current.Resources.TryGetValue(key, out var v) ? v as Style : null;

    private sealed record DirectionOption(string Value, string Label)
    {
        public override string ToString() => Label;
    }
}
