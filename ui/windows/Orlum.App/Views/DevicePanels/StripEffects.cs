// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Text.Json;
using Orlum.App.Controls;
using Orlum.App.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;

namespace Orlum.App.Views.DevicePanels;

/// <summary>Effect tiles for light strips and boards: plain names, still previews and the tile itself.</summary>
internal static class StripEffects
{
    /// <summary>The tile key for a solid colour.</summary>
    public const string SolidTile = "static";

    /// <summary>The built-in effects in the order the tiles show them.</summary>
    public static readonly string[] Order =
        [EffectPreview.StaticId, EffectPreview.BreathingId, EffectPreview.RainbowWaveId, EffectPreview.SpectrumCycleId, EffectPreview.GradientId];

    private static readonly string[] DefaultGradientColours = ["#1f5bff", "#ff7a00"];

    /// <summary>Plain names and one-line captions for the built-in effects; others use their own name and description.</summary>
    public static (string Name, string Caption)? Words(string id) => id switch
    {
        EffectPreview.StaticId => ("Solid", "One colour"),
        EffectPreview.BreathingId => ("Breathing", "Fades in and out"),
        EffectPreview.RainbowWaveId => ("Rainbow wave", "Colours run along"),
        EffectPreview.SpectrumCycleId => ("Colour cycle", "All lights change together"),
        EffectPreview.GradientId => ("Two-colour fade", "From one end to the other"),
        _ => null,
    };

    /// <summary>A still frame of the effect with its default settings, on 24 lights.</summary>
    public static List<Windows.UI.Color> TilePreview(string effectId)
    {
        var positions = EffectPreview.BuildLinearLayout(24);
        IReadOnlyDictionary<string, JsonElement>? p = effectId switch
        {
            SolidTile or EffectPreview.StaticId => Params(("color", "#1f5bff")),
            EffectPreview.BreathingId => Params(("color", "#1f5bff"), ("period_s", 4.0)),
            EffectPreview.SpectrumCycleId => Params(("period_s", 10.0)),
            EffectPreview.GradientId => Params(("colors", DefaultGradientColours)),
            _ => null,
        };
        // Breathing at mid-fade, the colour cycle on purple: frames that say what the effect does.
        var t = effectId switch { EffectPreview.BreathingId => 1.3, EffectPreview.SpectrumCycleId => 7.6, _ => 0.0 };
        var id = effectId == SolidTile ? EffectPreview.StaticId : effectId;
        return EffectPreview.RenderEffect(id, p, positions, t).Select(c => Windows.UI.Color.FromArgb(255, c.R, c.G, c.B)).ToList();
    }

    private static Dictionary<string, JsonElement> Params(params (string Key, object Value)[] values) =>
        values.ToDictionary(v => v.Key, v => JsonSerializer.SerializeToElement(v.Value), StringComparer.Ordinal);

    /// <summary>An effect tile: its preview (or a lighting icon for built-in effects), name and caption.</summary>
    /// <param name="previewId">Effect drawn in the tile's preview; null for built-in effects (no preview).</param>
    /// <param name="iconWithoutPreview">Show a lighting icon in place of a missing preview.</param>
    public static Button Tile(string name, string caption, string? previewId, bool iconWithoutPreview, Action onClick)
    {
        var content = new StackPanel { Spacing = 1 };
        if (previewId is not null)
        {
            var preview = new LedStripPreview { Height = 18, Margin = new Thickness(0, 0, 0, 9) };
            AutomationProperties.SetAccessibilityView(preview, AccessibilityView.Raw);
            preview.SetColors(TilePreview(previewId));
            content.Children.Add(preview);
        }
        else if (iconWithoutPreview)
        {
            var icon = new FontIcon { Glyph = Glyphs.Lighting, FontSize = 16, HorizontalAlignment = HorizontalAlignment.Left, Margin = new Thickness(0, 0, 0, 9) };
            ThemeBrushes.Bind(icon, FontIcon.ForegroundProperty, Res.Brush.TextSecondary);
            content.Children.Add(icon);
        }
        content.Children.Add(new TextBlock { Text = name, Style = UiFactory.S(Res.TextStyle.BodyStrong), TextTrimming = TextTrimming.CharacterEllipsis });
        var cap = UiFactory.Caption(caption);
        cap.TextTrimming = TextTrimming.CharacterEllipsis;
        content.Children.Add(cap);

        var tile = new Button
        {
            Content = content,
            Padding = new Thickness(12, 12, 12, 10),
            HorizontalAlignment = HorizontalAlignment.Stretch,
            HorizontalContentAlignment = HorizontalAlignment.Stretch,
            VerticalAlignment = VerticalAlignment.Stretch,
            VerticalContentAlignment = VerticalAlignment.Top,
            CornerRadius = new CornerRadius(8),
        };
        AutomationProperties.SetName(tile, name);
        AutomationProperties.SetHelpText(tile, caption);
        tile.Click += (_, _) => onClick();
        return tile;
    }
}
