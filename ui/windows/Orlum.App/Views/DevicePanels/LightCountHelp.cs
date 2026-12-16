// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Controls;
using Orlum.App.Services;
using Orlum.Client;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Windows.ApplicationModel.DataTransfer;

namespace Orlum.App.Views.DevicePanels;

/// <summary>
/// "Wrong number of lights?": light counts are read-only in the app (the owner's decision). The dialog explains why a
/// count can be wrong and offers, per part of the device, the <c>orlum zone resize</c> command to copy and run from a
/// terminal opened as administrator. A count changed that way updates the page by itself (<c>device.changed</c>).
/// </summary>
internal static class LightCountHelp
{
    /// <summary>True when the device has a part whose light count can be set.</summary>
    public static bool Applies(DeviceItem device) => device.Zones.Any(z => z.Resizable is not null);

    /// <summary>The copyable resize command for one zone, with a placeholder for the count.</summary>
    public static string Command(string deviceId, string zone) => $"orlum zone resize \"{deviceId}\" \"{zone}\" <number of lights>";

    /// <summary>The link that opens the dialog.</summary>
    public static HyperlinkButton Link(DeviceItem device, Func<string, string> zoneTitle)
    {
        var link = new HyperlinkButton { Content = "Wrong number of lights?" };
        link.Click += (_, _) => Show(link, device, zoneTitle, "Light strips can't", "Count the lights on the strip, or look it up on the box.");
        return link;
    }

    /// <summary>Open the dialog. <paramref name="what"/> starts "… tell your PC how many lights they have"; <paramref name="count"/> says how to find the number.</summary>
    public static void Show(FrameworkElement owner, DeviceItem device, Func<string, string> zoneTitle, string what, string count) =>
        ShowAsync(owner, device, zoneTitle, what, count).SafeFireAndForget("Light count help");

    private static async Task ShowAsync(FrameworkElement owner, DeviceItem device, Func<string, string> zoneTitle, string what, string count)
    {
        var content = new StackPanel { Spacing = 12, MaxWidth = 560 };
        content.Children.Add(Body(
            $"{what} tell your PC how many lights they have, so Orlum starts with a typical number. "
            + "If colours or effects don't line up, set the real number from a terminal opened as administrator. "
            + count));
        if (App.Capabilities.HasZoneResize)
        {
            content.Children.Add(Body("Copy the command, replace <number of lights> with the real number, and run it. The page updates by itself."));
            foreach (var zone in device.Zones.Where(z => z.Resizable is not null))
            {
                content.Children.Add(CommandBlock(device.Id, zone, zoneTitle(zone.Name), device.Zones.Count > 1));
            }
        }
        else
        {
            var old = UiFactory.Caption("The Orlum service on this PC is too old to change light counts. Update Orlum first.");
            old.TextWrapping = TextWrapping.Wrap;
            content.Children.Add(old);
        }
        var dialog = new ContentDialog
        {
            XamlRoot = owner.XamlRoot,
            Title = "Wrong number of lights?",
            Content = new ScrollViewer { Content = content, VerticalScrollBarVisibility = ScrollBarVisibility.Auto },
            CloseButtonText = "Close",
            DefaultButton = ContentDialogButton.Close,
            RequestedTheme = owner.ActualTheme,
        };
        try
        {
            await dialog.ShowAsync();
        }
        catch (Exception ex)
        {
            AppLog.Error("Showing the light-count help", ex); // e.g. another dialog is already open
        }
    }

    private static TextBlock Body(string text) =>
        new() { Text = text, TextWrapping = TextWrapping.Wrap, Style = UiFactory.S(Res.TextStyle.Body) };

    private static StackPanel CommandBlock(string deviceId, ZoneSummary zone, string name, bool named)
    {
        var command = Command(deviceId, zone.Name);
        var box = new TextBox
        {
            Text = command,
            IsReadOnly = true,
            FontFamily = new FontFamily("Cascadia Mono, Consolas"),
            TextWrapping = TextWrapping.Wrap,
        };
        AutomationProperties.SetName(box, named ? $"Command for {name}" : "Command");
        var copy = new Button { Content = "Copy", VerticalAlignment = VerticalAlignment.Top };
        AutomationProperties.SetName(copy, named ? $"Copy the command for {name}" : "Copy the command");
        copy.Click += (_, _) =>
        {
            var package = new DataPackage();
            package.SetText(command);
            Clipboard.SetContent(package);
            App.Shell.Announce("Copied the command");
            copy.Content = "Copied";
        };
        var line = new Grid { ColumnSpacing = 8 };
        line.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        line.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        line.Children.Add(box);
        Grid.SetColumn(copy, 1);
        line.Children.Add(copy);
        var block = new StackPanel { Spacing = 4 };
        var now = LightGroupWords.Lights(zone.LedCount);
        block.Children.Add(new TextBlock { Text = named ? $"{name} (now {now})" : $"Now {now}", Style = UiFactory.S(Res.TextStyle.Label) });
        block.Children.Add(line);
        return block;
    }
}
