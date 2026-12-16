// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Services;
using Microsoft.UI.Xaml;
using Windows.UI.ViewManagement;

namespace Orlum.App.Controls;

/// <summary>Picks the catalog art style (variant and token colours) for an element's current theme.</summary>
public static class ArtStyles
{
    private static readonly AccessibilitySettings Accessibility = new();
    private static readonly UISettings Ui = new();

    /// <summary>True while a Windows contrast theme is on.</summary>
    public static bool HighContrast => Accessibility.HighContrast;

    /// <summary>True when Windows "Animation effects" is on (reduced motion when false).</summary>
    public static bool AnimationsEnabled => Ui.AnimationsEnabled;

    /// <summary>The style for <paramref name="element"/>: dark variant in the dark theme, system colours in high contrast.</summary>
    public static CatalogArtStyle For(FrameworkElement element) => For(element.ActualTheme == ElementTheme.Dark);

    public static CatalogArtStyle For(bool dark)
    {
        if (HighContrast)
        {
            var palette = ArtPalette.HighContrast(
                Ui.UIElementColor(UIElementType.WindowText).ToSrgb(),
                Ui.UIElementColor(UIElementType.Window).ToSrgb(),
                Ui.UIElementColor(UIElementType.GrayText).ToSrgb());
            // Pick the variant by how dark the contrast theme's window colour is.
            var w = palette.Surface;
            var darkWindow = (0.2126 * w.R + 0.7152 * w.G + 0.0722 * w.B) < 128;
            return new CatalogArtStyle(darkWindow, palette);
        }
        return new CatalogArtStyle(dark, dark ? ArtPalette.Dark : ArtPalette.Light);
    }
}
