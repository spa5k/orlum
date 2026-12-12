// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Microsoft.UI;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Media;

namespace Lightsmith.App.Controls;

/// <summary>
/// Resolves <c>Ls*Brush</c> theme resources for an element's live <see cref="FrameworkElement.ActualTheme"/>
/// (and Windows high-contrast mode), so code-built elements follow live Light/Dark theme switches without restart.
/// </summary>
internal static class ThemeBrushes
{
    /// <summary>
    /// Set <paramref name="property"/> on <paramref name="element"/> to the <paramref name="key"/> brush for the
    /// element's own theme, and keep it in step when the app theme changes. Use this instead of
    /// <c>Application.Current.Resources[key]</c>, which resolves against the Windows app mode rather than the theme
    /// chosen in Settings (so secondary text went near-white in the app's Light theme while Windows was dark).
    /// </summary>
    public static void Bind(FrameworkElement element, DependencyProperty property, string key)
    {
        void Apply() => element.SetValue(property, Resolve(element, key));
        Apply();
        element.Loaded += (_, _) => Apply();
        element.ActualThemeChanged += (_, _) => Apply();
    }

    public static Brush Resolve(FrameworkElement element, string key)
    {
        var resources = Application.Current.Resources;
        var theme = ArtStyles.HighContrast ? "HighContrast" : element.ActualTheme == ElementTheme.Dark ? "Dark" : "Light";
        foreach (var dict in resources.MergedDictionaries.Append(resources))
        {
            if (dict.ThemeDictionaries.TryGetValue(theme, out var td)
                && td is ResourceDictionary rd
                && rd.TryGetValue(key, out var v)
                && v is Brush b)
            {
                return b;
            }
        }
        return resources.TryGetValue(key, out var any) && any is Brush fallback
            ? fallback
            : new SolidColorBrush(Colors.Gray);
    }
}
