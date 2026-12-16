// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Documents;

namespace Orlum.App.Controls;

/// <summary>
/// A reading at the right of a card: its value now and a small meter after it, as Windows shows a value at the left of
/// its slider. The value has a fixed width and figures of equal width, so the card does not move when the number
/// changes. Only the value is read by screen readers (the meter repeats it), and changes are never announced.
/// </summary>
internal sealed class ReadingMeter
{
    /// <summary>Width of the value; every meter on a page lines up.</summary>
    public const double ValueWidth = 84;

    /// <summary>Width of the meter.</summary>
    public const double BarWidth = 120;

    public ReadingMeter()
    {
        Value = new TextBlock
        {
            Style = UiFactory.S(Res.TextStyle.Body),
            Width = ValueWidth,
            TextAlignment = TextAlignment.Right,
            VerticalAlignment = VerticalAlignment.Center,
            TextTrimming = TextTrimming.CharacterEllipsis,
        };
        Typography.SetNumeralAlignment(Value, FontNumeralAlignment.Tabular);
        Bar = new ProgressBar { Width = BarWidth, Minimum = 0, Maximum = 100, VerticalAlignment = VerticalAlignment.Center, IsTabStop = false };
        AutomationProperties.SetAccessibilityView(Bar, AccessibilityView.Raw);
        Element = new Grid { ColumnSpacing = 12 };
        Element.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        Element.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        Element.Children.Add(Value);
        Grid.SetColumn(Bar, 1);
        Element.Children.Add(Bar);
    }

    /// <summary>The value and the meter, for a card's <c>Content</c>.</summary>
    public Grid Element { get; }

    public TextBlock Value { get; }

    public ProgressBar Bar { get; }

    /// <summary>Show <paramref name="text"/> and fill the meter to <paramref name="percent"/> (no meter when null).</summary>
    public void Set(string text, double? percent)
    {
        if (Value.Text != text)
        {
            Value.Text = text;
        }
        // The meter keeps its place when it has nothing to show, so values line up across cards.
        Bar.Opacity = percent is null ? 0 : 1;
        Bar.Value = Math.Clamp(percent ?? 0, 0, 100);
    }
}
