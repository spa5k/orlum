// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using CommunityToolkit.WinUI.Controls;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;

namespace Orlum.App.Controls;

/// <summary>
/// The settings under one heading, stacked the way Windows Settings stacks them: each item is its own card with a
/// small gap. Items are usually <see cref="SettingsRow"/>s and <see cref="SettingsExpanderRow"/>s; any other element
/// gets a card drawn around it. Collapsed items leave no gap. Give it <c>AutomationProperties.Name</c> (normally the
/// section title) so screen readers announce the group.
/// </summary>
public partial class SettingsGroup : ItemsControl
{
    public SettingsGroup()
    {
        IsTabStop = false;
    }

    protected override DependencyObject GetContainerForItemOverride() => new SettingsGroupItem();

    protected override bool IsItemItsOwnContainerOverride(object item) => item is SettingsGroupItem;

    protected override void PrepareContainerForItemOverride(DependencyObject element, object item)
    {
        base.PrepareContainerForItemOverride(element, item);
        if (element is not SettingsGroupItem container || item is not UIElement ui)
        {
            return;
        }
        if (!ReferenceEquals(container, item) && item is not (SettingsCard or SettingsExpander or Card or Border))
        {
            container.Style = UiFactory.S(Res.Style.SettingsGroupCardItem);
        }
        // Hide the container (and its gap) together with a collapsed row.
        container.Visibility = ui.Visibility;
        if (!ReferenceEquals(container, item))
        {
            ui.RegisterPropertyChangedCallback(VisibilityProperty, (s, _) => container.Visibility = ((UIElement)s).Visibility);
        }
    }

    protected override AutomationPeer OnCreateAutomationPeer() => new GroupPeer(this);

    /// <summary>A group that only joins the control view when it has a name.</summary>
    private sealed partial class GroupPeer(SettingsGroup owner) : FrameworkElementAutomationPeer(owner)
    {
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Group;

        protected override string GetClassNameCore() => nameof(SettingsGroup);

        protected override bool IsControlElementCore() =>
            !string.IsNullOrEmpty(Microsoft.UI.Xaml.Automation.AutomationProperties.GetName(Owner));

        protected override bool IsContentElementCore() => IsControlElementCore();
    }
}

/// <summary>One item of a <see cref="SettingsGroup"/>.</summary>
public partial class SettingsGroupItem : ContentControl
{
    public SettingsGroupItem()
    {
        IsTabStop = false;
    }

    // The container itself is invisible to UI Automation; its content is what matters.
    protected override AutomationPeer? OnCreateAutomationPeer() => null;
}
