// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;

namespace Lightsmith.App.Controls;

/// <summary>
/// One setting (design sample <c>RowView</c>): optional icon, a title, an optional description and the control on the
/// right (<see cref="ContentControl.Content"/>). When the row is narrower than <see cref="StackBelowWidth"/> the control
/// moves under the text. The control (when it is a <see cref="Control"/>) gets the row's title as its accessible name
/// and the description as help text, unless it already has a name. The row itself is a group with the same name and
/// help text; its two text lines stay out of the automation tree so they are not read twice. Put rows in a <see cref="SettingsGroup"/> for the grouped-card look.
/// <code>
/// &lt;controls:SettingsRow Header="Pointer speed" Description="1600 DPI" Glyph="&amp;#xE962;"&gt;
///     &lt;Slider ... /&gt;
/// &lt;/controls:SettingsRow&gt;
/// </code>
/// </summary>
public partial class SettingsRow : ContentControl
{
    public static readonly DependencyProperty HeaderProperty = DependencyProperty.Register(
        nameof(Header), typeof(string), typeof(SettingsRow), new PropertyMetadata("", OnTextChanged));

    public static readonly DependencyProperty DescriptionProperty = DependencyProperty.Register(
        nameof(Description), typeof(string), typeof(SettingsRow), new PropertyMetadata(null, OnTextChanged));

    public static readonly DependencyProperty GlyphProperty = DependencyProperty.Register(
        nameof(Glyph), typeof(string), typeof(SettingsRow), new PropertyMetadata(null, OnTextChanged));

    public static readonly DependencyProperty StackBelowWidthProperty = DependencyProperty.Register(
        nameof(StackBelowWidth), typeof(double), typeof(SettingsRow), new PropertyMetadata(460.0));

    private FrameworkElement? _icon, _description, _content;
    private bool _stacked;

    public SettingsRow()
    {
        IsTabStop = false;
        SizeChanged += (_, e) => UpdateLayoutMode(e.NewSize.Width);
    }

    /// <summary>The setting's name, in plain words.</summary>
    public string Header
    {
        get => (string)GetValue(HeaderProperty);
        set => SetValue(HeaderProperty, value);
    }

    /// <summary>One line of explanation; hidden when null or empty.</summary>
    public string? Description
    {
        get => (string?)GetValue(DescriptionProperty);
        set => SetValue(DescriptionProperty, value);
    }

    /// <summary>Segoe Fluent Icons glyph shown at the start; hidden when null.</summary>
    public string? Glyph
    {
        get => (string?)GetValue(GlyphProperty);
        set => SetValue(GlyphProperty, value);
    }

    /// <summary>Below this width the control moves under the text (narrow windows, large text).</summary>
    public double StackBelowWidth
    {
        get => (double)GetValue(StackBelowWidthProperty);
        set => SetValue(StackBelowWidthProperty, value);
    }

    protected override void OnApplyTemplate()
    {
        base.OnApplyTemplate();
        _icon = GetTemplateChild("IconPart") as FrameworkElement;
        _description = GetTemplateChild("DescriptionPart") as FrameworkElement;
        _content = GetTemplateChild("ContentPart") as FrameworkElement;
        _stacked = false;
        Refresh();
        UpdateLayoutMode(ActualWidth);
    }

    protected override void OnContentChanged(object oldContent, object newContent)
    {
        base.OnContentChanged(oldContent, newContent);
        LabelContent();
    }

    private static void OnTextChanged(DependencyObject d, DependencyPropertyChangedEventArgs e) => ((SettingsRow)d).Refresh();

    private void Refresh()
    {
        if (_icon is not null)
        {
            _icon.Visibility = string.IsNullOrEmpty(Glyph) ? Visibility.Collapsed : Visibility.Visible;
        }
        if (_description is not null)
        {
            _description.Visibility = string.IsNullOrEmpty(Description) ? Visibility.Collapsed : Visibility.Visible;
        }
        AutomationProperties.SetName(this, Header);
        AutomationProperties.SetHelpText(this, Description ?? "");
        LabelContent();
    }

    /// <summary>Give the row's control the row's title, unless the page named it already.</summary>
    private void LabelContent()
    {
        if (Content is Control control)
        {
            if (string.IsNullOrEmpty(AutomationProperties.GetName(control)) || ReferenceEquals(control.ReadLocalValue(LabelOwnerProperty), this))
            {
                AutomationProperties.SetName(control, Header);
                AutomationProperties.SetHelpText(control, Description ?? "");
                control.SetValue(LabelOwnerProperty, this);
            }
        }
    }

    /// <summary>Marks a name this row set (so a later Header change can update it).</summary>
    private static readonly DependencyProperty LabelOwnerProperty = DependencyProperty.RegisterAttached(
        "LabelOwner", typeof(object), typeof(SettingsRow), new PropertyMetadata(null));

    private void UpdateLayoutMode(double width)
    {
        if (_content is null || width <= 0 || Content is null)
        {
            return;
        }
        var stack = width < StackBelowWidth;
        if (stack == _stacked)
        {
            return;
        }
        _stacked = stack;
        Grid.SetRow(_content, stack ? 1 : 0);
        Grid.SetColumn(_content, stack ? 1 : 2);
        _content.HorizontalAlignment = stack ? HorizontalAlignment.Left : HorizontalAlignment.Right;
        _content.Margin = stack ? new Thickness(0, 8, 0, 0) : new Thickness(0);
    }

    protected override AutomationPeer OnCreateAutomationPeer() => new Card.GroupPeer(this);
}
