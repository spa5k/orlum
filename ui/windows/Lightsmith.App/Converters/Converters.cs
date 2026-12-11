// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Lightsmith.Client;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Data;
using Microsoft.UI.Xaml.Media;
using Windows.UI;

namespace Lightsmith.App.Converters;

// All converters are registered in Styles/Converters.xaml under the key shown in each summary.
// Converters taking ConverterParameter="Invert" flip their result.

internal static class ConverterHelpers
{
    public static bool IsInvert(object? parameter) =>
        parameter is string s && s.Equals("Invert", StringComparison.OrdinalIgnoreCase);
}

/// <summary><c>BoolToVisibility</c>: true → Visible. Parameter "Invert" flips.</summary>
public sealed partial class BoolToVisibilityConverter : IValueConverter
{
    public object Convert(object value, Type targetType, object parameter, string language) =>
        (value is true) ^ ConverterHelpers.IsInvert(parameter) ? Visibility.Visible : Visibility.Collapsed;

    public object ConvertBack(object value, Type targetType, object parameter, string language) =>
        (value is Visibility.Visible) ^ ConverterHelpers.IsInvert(parameter);
}

/// <summary><c>BoolNegation</c>: !value.</summary>
public sealed partial class BoolNegationConverter : IValueConverter
{
    public object Convert(object value, Type targetType, object parameter, string language) => value is not true;

    public object ConvertBack(object value, Type targetType, object parameter, string language) => value is not true;
}

/// <summary><c>NullToVisibility</c>: null, empty string or empty collection → Collapsed. Parameter "Invert" flips.</summary>
public sealed partial class NullToVisibilityConverter : IValueConverter
{
    public object Convert(object value, Type targetType, object parameter, string language)
    {
        var empty = value switch
        {
            null => true,
            string s => s.Length == 0,
            System.Collections.ICollection c => c.Count == 0,
            _ => false,
        };
        return empty ^ ConverterHelpers.IsInvert(parameter) ? Visibility.Collapsed : Visibility.Visible;
    }

    public object ConvertBack(object value, Type targetType, object parameter, string language) => throw new NotSupportedException();
}

/// <summary><c>DeviceStatusToBrush</c>: <see cref="DeviceStatus"/> → the <c>Status*Brush</c> resource (see Styles/Styles.xaml).</summary>
public sealed partial class DeviceStatusToBrushConverter : IValueConverter
{
    public static string ResourceKey(DeviceStatus status) => status switch
    {
        DeviceStatus.Ok => "StatusOkBrush",
        DeviceStatus.Offline => "StatusOfflineBrush",
        DeviceStatus.Busy => "StatusBusyBrush",
        DeviceStatus.AccessDenied => "StatusAccessDeniedBrush",
        DeviceStatus.Unsupported => "StatusUnsupportedBrush",
        _ => "StatusErrorBrush",
    };

    public object Convert(object value, Type targetType, object parameter, string language)
    {
        var key = ResourceKey(value is DeviceStatus s ? s : DeviceStatus.Error);
        return Application.Current.Resources.TryGetValue(key, out var brush) ? brush : new SolidColorBrush(Microsoft.UI.Colors.Gray);
    }

    public object ConvertBack(object value, Type targetType, object parameter, string language) => throw new NotSupportedException();
}

/// <summary><c>DeviceStatusToText</c>: <see cref="DeviceStatus"/> → "OK", "Offline", "Busy", "Access denied", "Unsupported", "Error".</summary>
public sealed partial class DeviceStatusToTextConverter : IValueConverter
{
    public static string Text(DeviceStatus status) => status switch
    {
        DeviceStatus.Ok => "OK",
        DeviceStatus.Offline => "Offline",
        DeviceStatus.Busy => "Busy",
        DeviceStatus.AccessDenied => "Access denied",
        DeviceStatus.Unsupported => "Unsupported",
        _ => "Error",
    };

    public object Convert(object value, Type targetType, object parameter, string language) =>
        Text(value is DeviceStatus s ? s : DeviceStatus.Error);

    public object ConvertBack(object value, Type targetType, object parameter, string language) => throw new NotSupportedException();
}

/// <summary><c>DeviceKindToGlyph</c>: device kind string → Segoe Fluent Icons glyph for a <c>FontIcon</c>.</summary>
public sealed partial class DeviceKindToGlyphConverter : IValueConverter
{
    public static string Glyph(string? kind) => kind switch
    {
        DeviceKinds.Keyboard => "",
        DeviceKinds.Mouse or DeviceKinds.Mousepad => "",
        DeviceKinds.Headset => "",
        DeviceKinds.Speaker => "",
        DeviceKinds.Light => "",
        DeviceKinds.LedStrip => "",
        DeviceKinds.Gpu => "",
        DeviceKinds.Cooler or DeviceKinds.FanHub => "",
        DeviceKinds.Motherboard or DeviceKinds.Dram => "",
        _ => "",
    };

    public object Convert(object value, Type targetType, object parameter, string language) => Glyph(value as string);

    public object ConvertBack(object value, Type targetType, object parameter, string language) => throw new NotSupportedException();
}

/// <summary><c>DeviceKindToText</c>: <c>led_strip</c> → "LED strip", <c>dram</c> → "Memory", ...</summary>
public sealed partial class DeviceKindToTextConverter : IValueConverter
{
    public static string Text(string? kind) => kind switch
    {
        DeviceKinds.Motherboard => "Motherboard",
        DeviceKinds.Dram => "Memory",
        DeviceKinds.Gpu => "Graphics card",
        DeviceKinds.Keyboard => "Keyboard",
        DeviceKinds.Mouse => "Mouse",
        DeviceKinds.Mousepad => "Mousepad",
        DeviceKinds.Headset => "Headset",
        DeviceKinds.Cooler => "Cooler",
        DeviceKinds.FanHub => "Fan hub",
        DeviceKinds.LedStrip => "LED strip",
        DeviceKinds.Light => "Light",
        DeviceKinds.Speaker => "Speaker",
        null or "" => "Device",
        _ => "Other",
    };

    public object Convert(object value, Type targetType, object parameter, string language) => Text(value as string);

    public object ConvertBack(object value, Type targetType, object parameter, string language) => throw new NotSupportedException();
}

/// <summary><c>ColorToBrush</c>: <see cref="Color"/> → <see cref="SolidColorBrush"/>.</summary>
public sealed partial class ColorToBrushConverter : IValueConverter
{
    public object Convert(object value, Type targetType, object parameter, string language) =>
        new SolidColorBrush(value is Color c ? c : Microsoft.UI.Colors.Transparent);

    public object ConvertBack(object value, Type targetType, object parameter, string language) =>
        value is SolidColorBrush b ? b.Color : Microsoft.UI.Colors.Transparent;
}

/// <summary><c>HexToBrush</c>: <c>"#rrggbb"</c> → <see cref="SolidColorBrush"/> (gray when unparsable).</summary>
public sealed partial class HexToBrushConverter : IValueConverter
{
    public object Convert(object value, Type targetType, object parameter, string language) =>
        new SolidColorBrush(ColorUtil.TryParseHex(value as string, out var r, out var g, out var b)
            ? Color.FromArgb(255, r, g, b)
            : Microsoft.UI.Colors.Gray);

    public object ConvertBack(object value, Type targetType, object parameter, string language) =>
        value is SolidColorBrush br ? ColorUtil.ToHex(br.Color.R, br.Color.G, br.Color.B) : "#000000";
}

/// <summary><c>BrightnessToPercent</c>: 0.0–1.0 → "75 %".</summary>
public sealed partial class BrightnessToPercentConverter : IValueConverter
{
    public object Convert(object value, Type targetType, object parameter, string language) =>
        value switch
        {
            float f => $"{Math.Round(f * 100)} %",
            double d => $"{Math.Round(d * 100)} %",
            _ => "",
        };

    public object ConvertBack(object value, Type targetType, object parameter, string language) => throw new NotSupportedException();
}
