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
/// The shared notice for a device page that has nothing to control (design D5, task 3.6), driven by
/// <see cref="DeviceSectionPlanner"/>'s <see cref="DeviceStatusPresentation"/>:
/// <list type="bullet">
/// <item>"can't control this yet": status <c>ok</c> but no zones and no properties. "Orlum can see this device
/// but can't control it yet." with a link to Add a device / Help.</item>
/// <item>status / hint: status not <c>ok</c> (offline, busy, permission needed, …): the status in words (also as a
/// pill, never colour only), the daemon's hint, and the help link where it helps.</item>
/// </list>
/// A <see cref="Card"/> named after its title, so screen readers announce it as a group; the hint text is selectable.
/// </summary>
public static class DeviceNotice
{
    /// <summary>Build the notice card for a device page plan's <see cref="DevicePagePlan.EmptyOrStatusState"/>.</summary>
    public static Card Create(DeviceStatusPresentation presentation, DevicePageMode mode, DeviceStatus status)
    {
        var res = Application.Current.Resources;
        var isStatus = mode == DevicePageMode.StatusHint;
        // A sleeping device (it has its own badge) is a state, not a problem.
        var isProblem = isStatus && presentation.Badge is null;
        var panel = new StackPanel { Spacing = 8 };

        var head = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 12 };
        head.Children.Add(new FontIcon
        {
            Glyph = isProblem ? Glyphs.Warning : Glyphs.Info,
            FontSize = 20,
            Foreground = (Brush)res[isProblem ? Res.Brush.Warn : Res.Brush.AccentText],
            VerticalAlignment = VerticalAlignment.Center,
        });
        var title = new TextBlock
        {
            Text = presentation.Title,
            Style = (Style)res[Res.TextStyle.SectionTitle],
            TextWrapping = TextWrapping.Wrap,
            VerticalAlignment = VerticalAlignment.Center,
        };
        AutomationProperties.SetHeadingLevel(title, AutomationHeadingLevel.Level2);
        head.Children.Add(title);
        if (isStatus)
        {
            head.Children.Add(new StatusPill { Text = presentation.Badge ?? StatusWords(status), Kind = StatusKindFor(status), VerticalAlignment = VerticalAlignment.Center });
        }
        panel.Children.Add(head);

        panel.Children.Add(new TextBlock { Text = presentation.Message, Style = (Style)res[Res.TextStyle.Body], TextWrapping = TextWrapping.Wrap });
        if (!string.IsNullOrWhiteSpace(presentation.Hint))
        {
            var hint = new TextBlock
            {
                Text = presentation.Hint,
                Style = (Style)res[Res.TextStyle.Caption],
                TextWrapping = TextWrapping.Wrap,
                IsTextSelectionEnabled = true,
            };
            panel.Children.Add(hint);
        }
        if (presentation.ShowHelpLink)
        {
            var link = new HyperlinkButton
            {
                Content = isProblem ? "Get help with this device" : "How to help add support",
                Padding = new Thickness(0),
                Margin = new Thickness(0, 4, 0, 0),
            };
            link.Click += (_, _) => App.Shell.NavigateTo(new NavRequest(NavKeys.AddDevice));
            panel.Children.Add(link);
        }
        var card = new Card { Content = panel };
        AutomationProperties.SetName(card, presentation.Title);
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
