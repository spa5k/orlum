// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using CommunityToolkit.WinUI.Controls;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Automation.Provider;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;

namespace Orlum.App.Controls;

/// <summary>
/// One setting, drawn as the card Windows Settings uses (the Windows Community Toolkit's <see cref="SettingsCard"/>):
/// an icon (<see cref="Glyph"/>), a title (<c>Header</c>), an optional line under it (<c>Description</c>) and the
/// control on the right (<c>Content</c>), which moves under the text on narrow windows. Set
/// <see cref="SettingsCard.ContentAlignment"/> to <c>Vertical</c> for a control that needs the full width. A row that
/// opens something is a link: use <see cref="Link"/>. The control gets the row's title as its accessible name and the
/// description as help text, unless the page named it already.
/// <code>
/// &lt;controls:SettingsRow Header="Pointer speed" Description="1600 DPI" Glyph="&amp;#xE962;"&gt;
///     &lt;Slider ... /&gt;
/// &lt;/controls:SettingsRow&gt;
/// </code>
/// </summary>
public partial class SettingsRow : SettingsCard
{
    public static readonly DependencyProperty GlyphProperty = DependencyProperty.Register(
        nameof(Glyph), typeof(string), typeof(SettingsRow), new PropertyMetadata(null, (d, e) => ((SettingsRow)d).HeaderIcon = Icon((string?)e.NewValue)!));

    /// <summary>Marks a name this row set (so a later title change can update it).</summary>
    private static readonly DependencyProperty LabelOwnerProperty = DependencyProperty.RegisterAttached(
        "LabelOwner", typeof(object), typeof(SettingsRow), new PropertyMetadata(null));

    private Action? _open;

    public SettingsRow()
    {
        HorizontalAlignment = HorizontalAlignment.Stretch;
        RegisterPropertyChangedCallback(HeaderProperty, (_, _) => ApplyNames());
        RegisterPropertyChangedCallback(DescriptionProperty, (_, _) => ApplyNames());
        RegisterPropertyChangedCallback(ContentProperty, (_, _) => ApplyNames());
    }

    /// <summary>Segoe Fluent Icons glyph shown at the start; none when null.</summary>
    public string? Glyph
    {
        get => (string?)GetValue(GlyphProperty);
        set => SetValue(GlyphProperty, value);
    }

    /// <summary>A card that opens something when clicked: a chevron at the end, and optional text before it.</summary>
    public static SettingsRow Link(string title, string? description, string? glyph, Action open, object? content = null)
    {
        var row = new SettingsRow { Header = title, Description = description!, Glyph = glyph, Content = content!, IsClickEnabled = true };
        row._open = open;
        row.Click += (_, _) => open();
        return row;
    }

    protected override AutomationPeer OnCreateAutomationPeer() => new RowPeer(this);

    internal static IconElement? Icon(string? glyph) => string.IsNullOrEmpty(glyph) ? null : new FontIcon { Glyph = glyph };

    private void ApplyNames()
    {
        var title = Header as string ?? "";
        var description = Description as string ?? "";
        if (title.Length > 0)
        {
            AutomationProperties.SetName(this, title);
            AutomationProperties.SetHelpText(this, description);
        }
        LabelControl(Content, title, description, this);
    }

    /// <summary>Give a row's control the row's title, unless the page named it already.</summary>
    internal static void LabelControl(object? content, string title, string description, DependencyObject owner)
    {
        // A button with words on it already says what it does.
        if (title.Length == 0 || content is not Control control || content is ButtonBase { Content: string }
            || !(string.IsNullOrEmpty(AutomationProperties.GetName(control)) || ReferenceEquals(control.ReadLocalValue(LabelOwnerProperty), owner)))
        {
            return;
        }
        AutomationProperties.SetName(control, title);
        AutomationProperties.SetHelpText(control, description);
        control.SetValue(LabelOwnerProperty, owner);
    }

    /// <summary>
    /// The toolkit's peer offers Invoke on clickable cards but does not implement it, so screen readers can't open
    /// them. This one does, and calls a row that isn't clickable a group.
    /// </summary>
    private sealed partial class RowPeer(SettingsRow owner) : FrameworkElementAutomationPeer(owner), IInvokeProvider
    {
        private SettingsRow Row => (SettingsRow)Owner;

        public void Invoke()
        {
            if (!Row.IsEnabled)
            {
                throw new ElementNotEnabledException();
            }
            // As a click does: after the caller has its answer, because opening a page removes this row.
            Row.DispatcherQueue.TryEnqueue(() => Row._open?.Invoke());
        }

        protected override AutomationControlType GetAutomationControlTypeCore() =>
            Row._open is null ? AutomationControlType.Group : AutomationControlType.Button;

        protected override string GetClassNameCore() => nameof(SettingsRow);

        protected override object? GetPatternCore(PatternInterface patternInterface) =>
            patternInterface == PatternInterface.Invoke ? (Row._open is null ? null : this) : base.GetPatternCore(patternInterface);
    }
}
