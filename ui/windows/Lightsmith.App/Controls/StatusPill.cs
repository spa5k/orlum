// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;

namespace Lightsmith.App.Controls;

/// <summary>Colour of a <see cref="StatusPill"/>'s dot. The text always says the same thing in words.</summary>
public enum StatusKind
{
    Neutral,
    Good,
    Warning,
    Bad,
    Accent,
}

/// <summary>
/// A small rounded label with a coloured dot and plain words ("Connected", "Battery low"). State is never colour
/// only: <see cref="Text"/> is required and is what UI Automation reads. In high contrast the dot uses system colours.
/// </summary>
public partial class StatusPill : Control
{
    public static readonly DependencyProperty TextProperty = DependencyProperty.Register(
        nameof(Text), typeof(string), typeof(StatusPill), new PropertyMetadata("", OnChanged));

    public static readonly DependencyProperty KindProperty = DependencyProperty.Register(
        nameof(Kind), typeof(StatusKind), typeof(StatusPill), new PropertyMetadata(StatusKind.Neutral, OnChanged));

    public static readonly DependencyProperty ShowDotProperty = DependencyProperty.Register(
        nameof(ShowDot), typeof(bool), typeof(StatusPill), new PropertyMetadata(true, OnChanged));

    public StatusPill()
    {
        IsTabStop = false;
    }

    public string Text
    {
        get => (string)GetValue(TextProperty);
        set => SetValue(TextProperty, value);
    }

    public StatusKind Kind
    {
        get => (StatusKind)GetValue(KindProperty);
        set => SetValue(KindProperty, value);
    }

    public bool ShowDot
    {
        get => (bool)GetValue(ShowDotProperty);
        set => SetValue(ShowDotProperty, value);
    }

    protected override void OnApplyTemplate()
    {
        base.OnApplyTemplate();
        Apply(false);
    }

    private static void OnChanged(DependencyObject d, DependencyPropertyChangedEventArgs e) => ((StatusPill)d).Apply(true);

    private void Apply(bool raise)
    {
        VisualStateManager.GoToState(this, Kind.ToString(), false);
        if (GetTemplateChild("DotPart") is UIElement dot)
        {
            dot.Visibility = ShowDot ? Visibility.Visible : Visibility.Collapsed;
        }
        var old = AutomationProperties.GetName(this);
        AutomationProperties.SetName(this, Text);
        if (raise && old != Text && FrameworkElementAutomationPeer.FromElement(this) is { } peer)
        {
            peer.RaisePropertyChangedEvent(AutomationElementIdentifiers.NameProperty, old, Text);
        }
    }

    protected override AutomationPeer OnCreateAutomationPeer() => new PillPeer(this);

    private sealed partial class PillPeer(StatusPill owner) : FrameworkElementAutomationPeer(owner)
    {
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Text;

        protected override string GetClassNameCore() => nameof(StatusPill);

        protected override string GetNameCore() => ((StatusPill)Owner).Text;

        protected override string GetLocalizedControlTypeCore() => "status";
    }
}
