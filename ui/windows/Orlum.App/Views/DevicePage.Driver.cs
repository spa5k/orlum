// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Orlum.App.Controls;
using Orlum.App.Services;
using Orlum.Client;

namespace Orlum.App.Views;

/// <summary>
/// "Experimental support": the switch at the top of a device's page when its driver is untested or switched off. It
/// says that the support is new, asks how it went, and lets the person switch it off when the device misbehaves.
/// </summary>
public sealed partial class DevicePage
{
    /// <summary>How long the device may take to close and open after the switch.</summary>
    private static readonly TimeSpan SwitchTime = TimeSpan.FromSeconds(6);

    private bool _switching;

    /// <summary>One switch per driver of the page's devices that is untested or off.</summary>
    private void BuildDriverSwitches()
    {
        Notice.Children.Clear();
        foreach (var group in PageDevices()
            .Where(d => d.Summary.Experimental || d.Summary.SwitchedOff)
            .GroupBy(d => d.Summary.Driver))
        {
            Notice.Children.Add(BuildDriverSwitch(group.Key, group.ToList()));
        }
    }

    private SettingsRow BuildDriverSwitch(string? driver, List<DeviceItem> devices)
    {
        var first = devices[0];
        var on = !first.Summary.SwitchedOff;
        var here = devices.Select(d => d.Id).ToHashSet();
        var others = driver is null ? [] : App.Store.Devices
            .Where(d => d.Summary.Driver == driver && !here.Contains(d.Id))
            .Select(d => d.Name).Distinct().ToList();
        var content = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 12 };
        if (on)
        {
            var tell = new HyperlinkButton { Content = "Tell us how it works", NavigateUri = new Uri(SupportCliLocator.DriverReportUrl) };
            AutomationProperties.SetName(tell, "Tell us how it works, on GitHub");
            content.Children.Add(tell);
        }
        var title = DeviceListWording.ExperimentalSwitch;
        var line = DeviceListWording.SwitchLine(on, lightsOnly: first.Kind == DeviceKinds.Gpu, others);
        if (driver is not null && PackCommand.CliPath is not null)
        {
            var toggle = new ToggleSwitch { OnContent = "On", OffContent = "Off", MinWidth = 0, IsOn = on, IsEnabled = !_switching };
            AutomationProperties.SetName(toggle, title);
            AutomationProperties.SetHelpText(toggle, line);
            toggle.Toggled += (_, _) => SwitchDriverAsync(driver, toggle, here).SafeFireAndForget("Switching a driver");
            content.Children.Add(toggle);
        }
        return new SettingsRow
        {
            Header = title,
            Description = line,
            Glyph = Glyphs.Info,
            Content = content,
            Margin = new Thickness(0, 0, 0, 16),
        };
    }

    private async Task SwitchDriverAsync(string driver, ToggleSwitch toggle, HashSet<string> ids)
    {
        if (_switching)
        {
            return; // the switch going back after a no
        }
        _switching = true;
        var shown = _device?.Id;
        var page = NavigationToken;
        toggle.IsEnabled = false;
        var on = toggle.IsOn;
        var result = await PackCommand.SwitchDriverAsync(driver, on);
        if (result == PackCommandResult.Done)
        {
            var done = await WaitForSwitchAsync(ids, on);
            App.Shell.Announce(on ? "Switched on" : "Switched off");
            if (!done)
            {
                App.Shell.ShowMessage(InfoBarSeverity.Informational, on ? "Switched on" : "Switched off",
                    "It takes full effect the next time you start your PC.");
            }
        }
        else
        {
            toggle.IsOn = !on;
            if (result == PackCommandResult.Failed)
            {
                App.Shell.ShowMessage(InfoBarSeverity.Error, on ? "Couldn't switch it on" : "Couldn't switch it off",
                    $"To see why, run \"orlum driver {(on ? "enable" : "disable")} {driver}\" in a terminal that runs as administrator.");
            }
        }
        _switching = false;
        toggle.IsEnabled = true;
        if (!page.IsCancellationRequested)
        {
            _signature = null;
            SelectDevice(shown);
        }
    }

    /// <summary>
    /// Whether the devices show the new state in time. They go and come back; one that stays away (a pack on trial that
    /// ended) counts as well.
    /// </summary>
    private static async Task<bool> WaitForSwitchAsync(HashSet<string> ids, bool on)
    {
        var end = DateTime.UtcNow + SwitchTime;
        while (true)
        {
            var devices = App.Store.Devices.Where(d => ids.Contains(d.Id)).ToList();
            if (devices.Count == ids.Count && devices.All(d => d.Summary.SwitchedOff != on))
            {
                return true;
            }
            if (DateTime.UtcNow > end)
            {
                return devices.Count < ids.Count;
            }
            await Task.Delay(200);
        }
    }
}
