// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Data;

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
