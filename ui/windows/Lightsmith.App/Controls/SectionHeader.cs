// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;

namespace Lightsmith.App.Controls;

/// <summary>
/// A section title with an optional one-line caption and an optional action on the right (design sample
/// <c>Ui.Section</c>). Announced as a level-2 heading named <see cref="Title"/>, so Narrator's heading navigation
/// (H / Shift+H in scan mode) moves between sections; the caption is read as plain text after it.
/// </summary>
public partial class SectionHeader : Control
{
    public static readonly DependencyProperty TitleProperty = DependencyProperty.Register(
        nameof(Title), typeof(string), typeof(SectionHeader), new PropertyMetadata("", OnChanged));

    public static readonly DependencyProperty CaptionProperty = DependencyProperty.Register(
        nameof(Caption), typeof(string), typeof(SectionHeader), new PropertyMetadata(null, OnChanged));

    public static readonly DependencyProperty ActionProperty = DependencyProperty.Register(
        nameof(Action), typeof(object), typeof(SectionHeader), new PropertyMetadata(null));

    public SectionHeader()
    {
        IsTabStop = false;
    }

    public string Title
    {
        get => (string)GetValue(TitleProperty);
        set => SetValue(TitleProperty, value);
    }

    public string? Caption
    {
        get => (string?)GetValue(CaptionProperty);
        set => SetValue(CaptionProperty, value);
    }

    /// <summary>Optional element on the right (a link or a small button), e.g. "Reset all buttons".</summary>
    public object? Action
    {
        get => GetValue(ActionProperty);
        set => SetValue(ActionProperty, value);
    }

    protected override void OnApplyTemplate()
    {
        base.OnApplyTemplate();
        Apply();
    }

    private static void OnChanged(DependencyObject d, DependencyPropertyChangedEventArgs e) => ((SectionHeader)d).Apply();

    private void Apply()
    {
        AutomationProperties.SetName(this, Title);
        if (GetTemplateChild("CaptionPart") is UIElement caption)
        {
            caption.Visibility = string.IsNullOrEmpty(Caption) ? Visibility.Collapsed : Visibility.Visible;
        }
    }

    protected override AutomationPeer OnCreateAutomationPeer() => new HeaderPeer(this);

    private sealed partial class HeaderPeer(SectionHeader owner) : FrameworkElementAutomationPeer(owner)
    {
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Text;

        protected override string GetClassNameCore() => nameof(SectionHeader);

        protected override string GetNameCore() => ((SectionHeader)Owner).Title;

        protected override AutomationHeadingLevel GetHeadingLevelCore() => AutomationHeadingLevel.Level2;
    }
}
