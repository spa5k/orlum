// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using CommunityToolkit.WinUI.Controls;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;

namespace Orlum.App.Controls;

/// <summary>
/// A setting with more settings inside (the Windows Community Toolkit's <see cref="SettingsExpander"/>): the same card
/// as a <see cref="SettingsRow"/> with its control on the right and a chevron, and rows with dividers under it
/// (<see cref="SettingsExpander.Items"/>, usually <see cref="SettingsRow"/>s). Use it to keep details out of sight:
/// the card says what is set now, the rows change it.
/// </summary>
public partial class SettingsExpanderRow : SettingsExpander
{
    public static readonly DependencyProperty GlyphProperty = DependencyProperty.Register(
        nameof(Glyph), typeof(string), typeof(SettingsExpanderRow),
        new PropertyMetadata(null, (d, e) => ((SettingsExpanderRow)d).HeaderIcon = SettingsRow.Icon((string?)e.NewValue)!));

    public SettingsExpanderRow()
    {
        HorizontalAlignment = HorizontalAlignment.Stretch;
        RegisterPropertyChangedCallback(HeaderProperty, (_, _) => ApplyNames());
        RegisterPropertyChangedCallback(DescriptionProperty, (_, _) => ApplyNames());
        RegisterPropertyChangedCallback(ContentProperty, (_, _) => ApplyNames());
    }

    /// <summary>The line under the title; none when null.</summary>
    public new string? Description
    {
        get => base.Description as string;
        set => base.Description = value!;
    }

    /// <summary>Segoe Fluent Icons glyph shown at the start; none when null.</summary>
    public string? Glyph
    {
        get => (string?)GetValue(GlyphProperty);
        set => SetValue(GlyphProperty, value);
    }

    private void ApplyNames()
    {
        var title = Header as string ?? "";
        var description = Description ?? "";
        if (title.Length > 0)
        {
            AutomationProperties.SetName(this, title);
            AutomationProperties.SetHelpText(this, description);
        }
        SettingsRow.LabelControl(Content, title, description, this);
    }
}
