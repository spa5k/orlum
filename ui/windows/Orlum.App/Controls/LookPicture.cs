// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Runtime.InteropServices.WindowsRuntime;
using Orlum.App.Services;
using Orlum.Client;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using Windows.UI;

namespace Orlum.App.Controls;

/// <summary>
/// The picture of a look on a profile's tile. An effect moves: it is drawn on a grid of 16 by 8 lights and stretched
/// until they run into each other, like a glow on a wall (<see cref="DrawAll"/>, for each frame). Other looks are their
/// colours flowing into each other, and lights that are off are dark with a power sign.
/// </summary>
public sealed partial class LookPicture : ContentControl
{
    private const int Columns = 16;
    private const int Rows = 8;

    /// <summary>A dim effect is drawn at this brightness at least, or its picture would only be black.</summary>
    private const float MinBrightness = 0.45f;

    private static readonly NormalizedPoint[] Positions = [.. Enumerable.Range(0, Columns * Rows)
        .Select(i => new NormalizedPoint((i % Columns + 0.5f) / Columns, (i / Columns + 0.5f) / Rows))];

    private readonly EffectSource? _effect;
    private readonly float _brightness;
    private readonly WriteableBitmap? _bitmap;
    private readonly SrgbColor[] _colours = [];
    private readonly byte[] _pixels = [];

    /// <summary>The picture of <paramref name="source"/>.</summary>
    public LookPicture(Source source, float brightness)
        : this(source is EffectSource ? [] : LookColors.Distinct(LookColors.Sample(source)), source is OffSource, Glyphs.Lighting)
    {
        if (source is not EffectSource effect)
        {
            return;
        }
        _effect = effect;
        _brightness = Math.Max(brightness, MinBrightness);
        _bitmap = new WriteableBitmap(Columns, Rows);
        _colours = new SrgbColor[Columns * Rows];
        _pixels = new byte[Columns * Rows * 4];
        Content = new Border { CornerRadius = new CornerRadius(4), Background = new ImageBrush { ImageSource = _bitmap, Stretch = Stretch.Fill } };
    }

    /// <summary>The picture of a look known by its colours only; <paramref name="glyph"/> shows when there are none.</summary>
    public LookPicture(IReadOnlyList<Color> colours, bool lightsOff, string glyph)
    {
        IsTabStop = false;
        HorizontalContentAlignment = HorizontalAlignment.Stretch;
        VerticalContentAlignment = VerticalAlignment.Stretch;
        AutomationProperties.SetAccessibilityView(this, AccessibilityView.Raw);
        Content = new Border
        {
            CornerRadius = new CornerRadius(4),
            Background = Brush(colours, lightsOff),
            Child = colours.Count == 0 ? Badge(lightsOff ? Glyphs.Power : glyph, 24) : null,
        };
    }

    /// <summary>Whether the picture changes over time.</summary>
    public bool IsAnimated => _effect is not null && EffectPreview.IsSourceAnimated(_effect);

    /// <summary>Draw one frame of <paramref name="pictures"/>; with animations off in Windows, how the looks start.</summary>
    public static void DrawAll(IEnumerable<LookPicture> pictures, double seconds)
    {
        var t = PreviewTimer.AnimationsEnabled ? seconds : 0;
        foreach (var picture in pictures)
        {
            picture.Draw(t);
        }
    }

    private void Draw(double seconds)
    {
        if (_bitmap is null)
        {
            return;
        }
        EffectPreview.RenderSource(_effect, _brightness, Positions, seconds, _colours);
        for (var i = 0; i < _colours.Length; i++)
        {
            var c = _colours[i];
            (_pixels[i * 4], _pixels[i * 4 + 1], _pixels[i * 4 + 2], _pixels[i * 4 + 3]) = (c.B, c.G, c.R, 255);
        }
        _pixels.CopyTo(0, _bitmap.PixelBuffer, 0, _pixels.Length);
        _bitmap.Invalidate();
    }

    /// <summary>A grey sign in the middle of a dark picture.</summary>
    public static FontIcon Badge(string glyph, double size) => new()
    {
        Glyph = glyph,
        FontSize = size,
        Foreground = new SolidColorBrush(Color.FromArgb(255, 0x8a, 0x8a, 0x8a)),
        HorizontalAlignment = HorizontalAlignment.Center,
        VerticalAlignment = VerticalAlignment.Center,
    };

    /// <summary>The colours flowing into each other from corner to corner; dark when there are none.</summary>
    public static Brush Brush(IReadOnlyList<Color> colours, bool lightsOff)
    {
        if (colours.Count == 0)
        {
            // The same near-black in both themes: lights that are off look dark.
            return new SolidColorBrush(lightsOff ? Color.FromArgb(255, 0x1c, 0x1c, 0x1c) : Color.FromArgb(255, 0x3a, 0x3a, 0x3a));
        }
        var brush = new LinearGradientBrush { StartPoint = new Windows.Foundation.Point(0, 0), EndPoint = new Windows.Foundation.Point(1, 1) };
        if (colours.Count == 1)
        {
            brush.GradientStops.Add(new GradientStop { Color = colours[0], Offset = 0 });
            brush.GradientStops.Add(new GradientStop { Color = Shade(colours[0], 0.55), Offset = 1 });
            return brush;
        }
        for (var i = 0; i < colours.Count; i++)
        {
            brush.GradientStops.Add(new GradientStop { Color = colours[i], Offset = (double)i / (colours.Count - 1) });
        }
        return brush;
    }

    private static Color Shade(Color c, double k) => Color.FromArgb(255, (byte)(c.R * k), (byte)(c.G * k), (byte)(c.B * k));
}
