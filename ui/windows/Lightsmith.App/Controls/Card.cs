// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;

namespace Lightsmith.App.Controls;

/// <summary>
/// A rounded surface (design sample <c>Ui.Card</c>): card background, hairline stroke, radius 8, padding 20.
/// Style: implicit in <c>Styles/Controls.xaml</c>. With <c>AutomationProperties.Name</c> set it is announced as a
/// group of that name; without one it stays out of the control view.
/// </summary>
public partial class Card : ContentControl
{
    public Card()
    {
        IsTabStop = false;
    }

    protected override AutomationPeer OnCreateAutomationPeer() => new GroupPeer(this);

    /// <summary>A group peer that only joins the control view when the element has a name.</summary>
    internal sealed partial class GroupPeer(ContentControl owner) : FrameworkElementAutomationPeer(owner)
    {
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Group;

        protected override string GetClassNameCore() => Owner.GetType().Name;

        protected override bool IsControlElementCore() => !string.IsNullOrEmpty(AutomationProperties.GetName(Owner));

        protected override bool IsContentElementCore() => IsControlElementCore();
    }
}
