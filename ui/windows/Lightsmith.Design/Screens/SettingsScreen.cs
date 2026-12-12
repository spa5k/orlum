// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media.Imaging;

namespace Lightsmith.Design.Screens;

/// <summary>Settings: start-up, theme, notifications, updates, privacy, about, and a collapsed Advanced section.</summary>
public sealed class SettingsScreen : Screen
{
    public SettingsScreen() : base("Settings", null)
    {
        // ---- General ----
        var hidden = Ui.Toggle(State.StartMinimised, v => State.StartMinimised = v);
        hidden.IsEnabled = State.StartWithWindows;
        Add(Ui.Section("General"));
        Add(Ui.Rows(
            new RowView("Start with Windows", "Your lights and fan settings are ready as soon as you sign in.",
                Ui.Toggle(State.StartWithWindows, v => { State.StartWithWindows = v; hidden.IsEnabled = v; }), ""),
            new RowView("Start hidden", "Opens quietly in the notification area next to the clock.", hidden, ""),
            new RowView("Keep running when I close the window", "So scenes and automations keep working.",
                Ui.Toggle(State.CloseToTray, v => State.CloseToTray = v), "\uE768")));

        // ---- Appearance ----
        var theme = new Segmented(["System", "Light", "Dark"], State.Theme);
        theme.Named("Theme");
        theme.Changed += i =>
        {
            State.Theme = i;
            Window.ApplyTheme();
        };
        Add(Ui.Section("Appearance"));
        Add(Ui.Rows(new RowView("Theme", "System follows your Windows setting.", theme, "")));

        // ---- Notifications ----
        Add(Ui.Section("Notifications"));
        Add(Ui.Rows(
            new RowView("Low battery", "When a wireless device drops below 15%.", Ui.Toggle(State.NotifyLowBattery, v => State.NotifyLowBattery = v), ""),
            new RowView("Device disconnected", "When a device is unplugged or goes out of range.", Ui.Toggle(State.NotifyDisconnected, v => State.NotifyDisconnected = v), ""),
            new RowView("PC running hot", "When the processor or graphics card stays above 85 °C.", Ui.Toggle(State.NotifyHot, v => State.NotifyHot = v), "")));

        // ---- Updates ----
        var checkRow = new RowView("Lightsmith is up to date", "Version 0.1.0 · Last checked today", null, "");
        var check = new Button { Content = "Check now", MinWidth = 104 };
        var timer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(1400) };
        timer.Tick += (_, _) =>
        {
            timer.Stop();
            check.IsEnabled = true;
            check.Content = "Check now";
            checkRow.TitleText.Text = "Lightsmith is up to date";
            checkRow.SetDesc("Version 0.1.0 · Last checked just now");
        };
        check.Click += (_, _) =>
        {
            check.IsEnabled = false;
            check.Content = "Checking…";
            checkRow.TitleText.Text = "Checking for updates…";
            timer.Start();
        };
        checkRow.Children.Add(check.At(2).Mid());
        Add(Ui.Section("Updates"));
        Add(Ui.Rows(
            checkRow,
            new RowView("Install updates automatically", "New device support and fixes arrive on their own.", Ui.Toggle(State.AutoUpdate, v => State.AutoUpdate = v), "")));

        // ---- Privacy ----
        Add(Ui.Section("Privacy"));
        Add(Ui.Rows(
            new RowView("Everything stays on this PC", "Lightsmith works without an account and without the internet.", null, ""),
            new RowView("Share anonymous diagnostics", "Off unless you turn it on. Helps fix problems with devices like yours; never includes personal details.",
                Ui.Toggle(State.ShareDiagnostics, v => State.ShareDiagnostics = v), "")));

        // ---- About ----
        var logo = new Image { Source = new BitmapImage(new Uri("ms-appx:///Assets/Lightsmith.png")), Width = 44, Height = 44 };
        var source = new HyperlinkButton { Content = "github.com/spa5k/lightsmith", NavigateUri = new Uri("https://github.com/spa5k/lightsmith"), Padding = new Thickness(8, 4, 8, 4) };
        var about = Ui.G("A,*", 16, logo, Ui.V(2, Ui.Big("Lightsmith", 20), Ui.T("Version 0.1.0 · design sample with demo data", 12, Pal.Text2, wrap: true)).Mid());
        about.Padding = new Thickness(20, 16, 20, 16);
        Add(Ui.Section("About"));
        Add(Ui.Rows(
            about,
            new RowView("Free and open source", "Licensed under the GNU General Public License, version 3 or later (GPL-3.0-or-later).", null, ""),
            new RowView("Source code", "Read the code, report a problem or suggest a device.", source, "")));

        // ---- Advanced ----
        var status = Ui.H(8, Ui.Dot(Pal.Text3), Ui.T("Not connected (demo data)", 13, Pal.Text2));
        var advanced = Ui.V(0,
            new RowView("Background service", "The part of Lightsmith that talks to your devices.", status, ""),
            Ui.Divider(),
            new RowView("Logs folder", "%LOCALAPPDATA%\\Lightsmith\\logs", Mock("Open folder", "Nothing to open"), ""),
            Ui.Divider(),
            new RowView("Diagnostics", "Save a file with device and version details to attach to a bug report.", Mock("Save file", "Nothing saved"), ""));
        var expander = new Expander
        {
            Header = Ui.H(12, Ui.Icon("", 16, Pal.Text2), Ui.V(1, Ui.T("Advanced"), Ui.T("Service status, logs and diagnostics", 12, Pal.Text2)).Mar(0, 10, 0, 10)),
            Content = advanced, HorizontalAlignment = HorizontalAlignment.Stretch, HorizontalContentAlignment = HorizontalAlignment.Stretch,
            Padding = new Thickness(0), Margin = new Thickness(0, 32, 0, 0), IsExpanded = false,
        };
        expander.Named("Advanced");
        Add(expander);
    }

    /// <summary>A button that only pretends: this sample never touches files or the service.</summary>
    private static Button Mock(string text, string after)
    {
        var b = new Button { Content = text, MinWidth = 104 };
        var timer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(2) };
        timer.Tick += (_, _) =>
        {
            timer.Stop();
            b.Content = text;
            b.IsEnabled = true;
        };
        b.Click += (_, _) =>
        {
            b.Content = $"{after} (demo)";
            b.IsEnabled = false;
            timer.Start();
        };
        return b;
    }
}
