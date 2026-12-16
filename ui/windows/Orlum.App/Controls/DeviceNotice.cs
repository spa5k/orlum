// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Services;
using Orlum.Client;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

namespace Orlum.App.Controls;

/// <summary>
/// The shared notice for a device page that has nothing to control, driven by <see cref="DeviceSectionPlanner"/>'s
/// <see cref="DeviceStatusPresentation"/>: one calm card, like Windows Settings' cards, that says in plain words what
/// is wrong and what to do, with "Get help" on the right where it helps. The service's own reason (the hint) is not
/// on the card: it is inside the card's Details, selectable, for when someone asks for help.
/// </summary>
public static class DeviceNotice
{
    /// <summary>Build the notice card for a device page plan's <see cref="DevicePagePlan.EmptyOrStatusState"/>.</summary>
    public static FrameworkElement Create(DeviceStatusPresentation presentation, DevicePageMode mode, DeviceStatus status)
    {
        ArgumentNullException.ThrowIfNull(presentation);
        // A sleeping device (it has its own badge) is a state, not a problem.
        var isProblem = mode == DevicePageMode.StatusHint && presentation.Badge is null && status != DeviceStatus.Offline;
        var glyph = isProblem ? Glyphs.Warning : Glyphs.Info;
        HyperlinkButton? help = null;
        if (presentation.ShowHelpLink)
        {
            help = new HyperlinkButton { Content = isProblem ? "Get help" : "How to help add support" };
            AutomationProperties.SetName(help, isProblem ? "Get help with this device" : "How to help add support");
            help.Click += (_, _) => App.Shell.NavigateTo(new NavRequest(NavKeys.AddDevice));
        }

        FrameworkElement card;
        if (string.IsNullOrWhiteSpace(presentation.Hint))
        {
            card = new SettingsRow { Header = presentation.Title, Description = presentation.Message, Glyph = glyph, Content = help! };
        }
        else
        {
            var details = new TextBlock
            {
                Text = presentation.Hint,
                Style = UiFactory.S(Res.TextStyle.Caption),
                TextWrapping = TextWrapping.Wrap,
                IsTextSelectionEnabled = true,
                MaxWidth = 520,
            };
            ThemeBrushes.Bind(details, TextBlock.ForegroundProperty, Res.Brush.TextSecondary);
            AutomationProperties.SetName(details, presentation.Hint);
            card = new SettingsExpanderRow
            {
                Header = presentation.Title,
                Description = presentation.Message,
                Glyph = glyph,
                Content = help!,
                Items = [new SettingsRow { Header = "Details", Description = "The technical reason, for when you ask for help", Content = details }],
            };
        }
        AutomationProperties.SetHeadingLevel(card, AutomationHeadingLevel.Level2);
        return card;
    }

    /// <summary>A device status in plain words (for pills and tiles).</summary>
    public static string StatusWords(DeviceStatus status, string kind = "", string deviceId = "") =>
        DeviceWording.IsAsleep(status, kind, deviceId) ? DeviceWording.AsleepWords(kind) : PlainStatusWords(status);

    private static string PlainStatusWords(DeviceStatus status) => status switch
    {
        DeviceStatus.Ok => "Connected",
        DeviceStatus.Offline => "Offline",
        DeviceStatus.Busy => "In use by another app",
        DeviceStatus.AccessDenied => "Permission needed",
        DeviceStatus.Unsupported => "Not supported yet",
        _ => "Not responding",
    };

    public static StatusKind StatusKindFor(DeviceStatus status) => status switch
    {
        DeviceStatus.Ok => StatusKind.Good,
        DeviceStatus.Offline => StatusKind.Neutral,
        DeviceStatus.Error => StatusKind.Bad,
        _ => StatusKind.Warning,
    };
}
