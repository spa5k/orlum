// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;

namespace Lightsmith.App.Controls;

/// <summary>
/// A card of rows separated by hairlines, like Windows Settings (design sample <c>Ui.Rows</c>). Items are usually
/// <see cref="SettingsRow"/>s but can be any element; each is wrapped in a <see cref="SettingsGroupItem"/> that draws
/// the divider above every item but the first. Collapsed items take no divider. Give it
/// <c>AutomationProperties.Name</c> (normally the section title) so screen readers announce the group.
/// </summary>
public partial class SettingsGroup : ItemsControl
{
    public SettingsGroup()
    {
        IsTabStop = false;
        LayoutUpdated += (_, _) => UpdateDividers();
    }

    protected override DependencyObject GetContainerForItemOverride() => new SettingsGroupItem();

    protected override bool IsItemItsOwnContainerOverride(object item) => item is SettingsGroupItem;

    protected override void PrepareContainerForItemOverride(DependencyObject element, object item)
    {
        base.PrepareContainerForItemOverride(element, item);
        if (element is SettingsGroupItem container && item is UIElement ui)
        {
            // Hide the container (and its divider) together with a collapsed row.
            container.Visibility = ui.Visibility;
            ui.RegisterPropertyChangedCallback(VisibilityProperty, (s, _) => container.Visibility = ((UIElement)s).Visibility);
        }
    }

    private void UpdateDividers()
    {
        var first = true;
        for (var i = 0; i < Items.Count; i++)
        {
            if (ContainerFromIndex(i) is not SettingsGroupItem c)
            {
                continue;
            }
            var show = !first && c.Visibility == Visibility.Visible;
            if (c.ShowDivider != show)
            {
                c.ShowDivider = show;
            }
            if (c.Visibility == Visibility.Visible)
            {
                first = false;
            }
        }
    }

    protected override AutomationPeer OnCreateAutomationPeer() => new GroupPeer(this);

    // A plain element peer (not ItemsControlAutomationPeer): the items are elements, not data, so their own peers
    // (rows, toggles, sliders) are the group's children.
    private sealed partial class GroupPeer(SettingsGroup owner) : FrameworkElementAutomationPeer(owner)
    {
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Group;

        protected override string GetClassNameCore() => nameof(SettingsGroup);
    }
}

/// <summary>Container of one <see cref="SettingsGroup"/> item: the item plus the hairline above it.</summary>
public partial class SettingsGroupItem : ContentControl
{
    public static readonly DependencyProperty ShowDividerProperty = DependencyProperty.Register(
        nameof(ShowDivider), typeof(bool), typeof(SettingsGroupItem), new PropertyMetadata(false, OnShowDividerChanged));

    public SettingsGroupItem()
    {
        IsTabStop = false;
        HorizontalContentAlignment = HorizontalAlignment.Stretch;
    }

    public bool ShowDivider
    {
        get => (bool)GetValue(ShowDividerProperty);
        set => SetValue(ShowDividerProperty, value);
    }

    protected override void OnApplyTemplate()
    {
        base.OnApplyTemplate();
        Apply();
    }

    private static void OnShowDividerChanged(DependencyObject d, DependencyPropertyChangedEventArgs e) => ((SettingsGroupItem)d).Apply();

    private void Apply()
    {
        if (GetTemplateChild("DividerPart") is UIElement divider)
        {
            divider.Visibility = ShowDivider ? Visibility.Visible : Visibility.Collapsed;
        }
    }

    // The container itself is invisible to UI Automation; its content is what matters.
    protected override AutomationPeer? OnCreateAutomationPeer() => null;
}
