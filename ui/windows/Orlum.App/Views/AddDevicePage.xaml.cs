// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Collections.Specialized;
using System.ComponentModel;
using Orlum.App.Controls;
using Orlum.App.Services;
using Orlum.Client;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Navigation;
using Windows.ApplicationModel.DataTransfer;

namespace Orlum.App.Views;

/// <summary>
/// Add a device, like Windows Settings' "Add a device": one obvious "Look again" card that shows its progress and its
/// result, then only what helps. Devices Orlum found but can't control say why and what to do; apps that get in the way
/// are listed only when there are some; "My device isn't listed" has the things to try, and asking for support keeps
/// its commands to copy inside an expander. The only commands it runs are Keep and Remove for a device that was added
/// on this PC (<c>AddDevicePage.Packs.cs</c>).
/// </summary>
public sealed partial class AddDevicePage : ShellPage
{
    private static readonly (string Label, string Command)[] SupportCommands =
    [
        ("List the USB devices on this PC", "orlum support enumerate"),
        ("Start a session for your device, with the numbers from the list", "orlum support session start --vid <vid> --pid <pid> --name my-device"),
        ("Make a bundle with personal details removed", "orlum support bundle"),
        ("Check every file in the bundle", "orlum support review"),
        ("Approve the bundle", "orlum support review --approve"),
        ("Write a device request to post on GitHub", "orlum support report --template device-request"),
    ];

    private readonly SettingsRow _scan = new() { Glyph = Glyphs.Devices };
    private readonly Button _lookAgain = new() { Content = "Look again", MinWidth = 120 };
    private readonly ProgressRing _ring = new() { Width = 20, Height = 20, IsActive = false, Visibility = Visibility.Collapsed };

    private readonly StackPanel _attention = new() { Visibility = Visibility.Collapsed };
    private readonly SettingsGroup _attentionList = new();
    private readonly StackPanel _conflictsSection = new() { Visibility = Visibility.Collapsed };
    private readonly SettingsGroup _conflictsList = new();
    private readonly StackPanel _help = new();
    private readonly SettingsExpanderRow _notListed = new()
    {
        Header = "My device isn't listed",
        Description = "Things to try first",
        Glyph = Glyphs.Help,
    };
    private readonly SettingsExpanderRow _support = new()
    {
        Header = "Ask for support for your device",
        Description = "Collect safe details about it so it can be added. Nothing is sent until you've checked it.",
        Glyph = "\uE8F2",
    };

    private readonly HashSet<DeviceItem> _watched = [];
    private ConflictsResult? _conflicts;
    private string? _conflictsError;
    private bool _scanning;
    private bool _checking;
    private DevicesRescanResult? _result;
    private string _attentionSignature = "";

    public AddDevicePage()
    {
        InitializeComponent();
        PageLayout.Breadcrumbs = [Crumb.Devices];

        _lookAgain.Style = (Style)Application.Current.Resources["AccentButtonStyle"];
        AutomationProperties.SetName(_lookAgain, "Look again");
        _lookAgain.Click += (_, _) => RunLookAgainAsync().SafeFireAndForget("Looking for devices");
        var action = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 12, VerticalAlignment = VerticalAlignment.Center };
        AutomationProperties.SetAccessibilityView(_ring, AccessibilityView.Raw);
        action.Children.Add(_ring);
        action.Children.Add(_lookAgain);
        _scan.Content = action;
        Body.Children.Add(_scan);

        BuildPacks();

        AutomationProperties.SetName(_attentionList, "Found, but Orlum can't control them");
        _attention.Children.Add(new SectionHeader { Title = "Found, but Orlum can't control them" });
        _attention.Children.Add(_attentionList);
        Body.Children.Add(_attention);

        AutomationProperties.SetName(_conflictsList, "Apps that get in the way");
        _conflictsSection.Children.Add(new SectionHeader { Title = "Apps that get in the way" });
        _conflictsSection.Children.Add(_conflictsList);
        Body.Children.Add(_conflictsSection);

        var helpList = new SettingsGroup();
        AutomationProperties.SetName(helpList, "Help");
        _notListed.Items = BuildNotListedSteps();
        _support.Items = BuildSupportSteps();
        helpList.Items.Add(_notListed);
        helpList.Items.Add(_support);
        _help.Children.Add(new SectionHeader { Title = "Help" });
        _help.Children.Add(helpList);
        Body.Children.Add(_help);
    }

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        PageLayout.RegisterSection("look-again", "Look again", _scan);
        PageLayout.RegisterSection("added", "Added on this PC", _packsSection);
        PageLayout.RegisterSection("uncontrollable", "Found, but Orlum can't control them", _attention);
        PageLayout.RegisterSection("conflicts", "Apps that get in the way", _conflictsSection);
        PageLayout.RegisterSection("not-listed", "My device isn't listed", _notListed);
        PageLayout.RegisterSection("support", "Ask for support for your device", _support);
        PageLayout.RegisterSection("troubleshooting", "Help", _help);

        App.Store.Devices.CollectionChanged += OnDevicesChanged;
        App.Store.Refreshed += OnRefreshed;
        App.Properties.DescriptorsChanged += OnDescriptorsChanged;
        App.Capabilities.Changed += OnCapabilitiesChanged;

        RebuildAttention();
        UpdateScan();
        StartPacks();
        CheckConflictsAsync().SafeFireAndForget("Checking for other lighting apps");
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        base.OnNavigatedFrom(e);
        StopPacks();
        App.Store.Devices.CollectionChanged -= OnDevicesChanged;
        App.Store.Refreshed -= OnRefreshed;
        App.Properties.DescriptorsChanged -= OnDescriptorsChanged;
        App.Capabilities.Changed -= OnCapabilitiesChanged;
        foreach (var d in _watched)
        {
            d.PropertyChanged -= OnDeviceChanged;
        }
        _watched.Clear();
    }

    public override bool NavigateToSection(string section)
    {
        if (string.Equals(section, "not-listed", StringComparison.OrdinalIgnoreCase))
        {
            _notListed.IsExpanded = true;
        }
        else if (string.Equals(section, "support", StringComparison.OrdinalIgnoreCase))
        {
            _support.IsExpanded = true;
        }
        return base.NavigateToSection(section);
    }

    // ------------------------------------------------------------------ Look again

    /// <summary>
    /// Ask the service to look for devices again, then reload the list. Returns what changed, or null when it failed
    /// (the error is shown).
    /// </summary>
    internal static async Task<DevicesRescanResult?> LookAgainAsync()
    {
        try
        {
            var result = await App.Connection.RequireClient().RescanAsync();
            await App.Store.RefreshAsync();
            return result;
        }
        catch (OrlumException ex)
        {
            App.Shell.ShowError("Couldn't look for devices", ex);
        }
        catch (Exception ex)
        {
            AppLog.Error("Looking for devices", ex);
            App.Shell.ShowMessage(InfoBarSeverity.Error, "Couldn't look for devices", ex.Message);
        }
        return null;
    }

    /// <summary>The result of looking again in one sentence.</summary>
    internal static string Describe(DevicesRescanResult result, int needsHelp = 0) =>
        DeviceListWording.RescanResult(result.Added.Count, result.Opening.Count, result.Removed.Count, ListedCount(), needsHelp);

    /// <summary>How many entries the Devices list has (memory sticks are one, This PC isn't listed).</summary>
    private static int ListedCount() => App.Store.Devices.Where(d => d.Kind != DeviceKinds.System)
        .Select(d => NavigationModel.GroupedKinds.Contains(d.Kind) ? d.Kind : d.Id).Distinct().Count();

    private async Task RunLookAgainAsync()
    {
        if (_scanning)
        {
            return;
        }
        _scanning = true;
        _result = null;
        UpdateScan();
        // A look that ends at once still shows that it happened.
        var shown = Task.Delay(TimeSpan.FromMilliseconds(900));
        var result = await LookAgainAsync();
        await CheckConflictsAsync();
        await shown;
        _scanning = false;
        _result = result;
        RebuildAttention();
        UpdateScan();
        if (result is not null)
        {
            App.Shell.Announce($"{_scan.Header}. {_scan.Description}");
        }
        _lookAgain.Focus(FocusState.Programmatic);
    }

    private void UpdateScan()
    {
        _lookAgain.IsEnabled = !_scanning && App.Connection.IsConnected;
        _lookAgain.Content = _scanning ? "Looking…" : "Look again";
        _ring.IsActive = _scanning;
        _ring.Visibility = _scanning ? Visibility.Visible : Visibility.Collapsed;
        if (_scanning)
        {
            _scan.Header = "Looking for devices…";
            _scan.Description = "Checking USB, wireless receivers and the inside of this PC";
            return;
        }

        var total = ListedCount();
        var attention = _attentionList.Items.Count;
        var notes = new List<string>();
        if (_result is not null)
        {
            notes.Add(Describe(_result, attention));
        }
        if (total == 0)
        {
            notes.Add("Plug your device in and switch it on, then look again.");
        }
        else if (attention > 0)
        {
            notes.Add(attention == 1 ? "1 device needs your help below." : $"{attention} devices need your help below.");
        }
        if (_conflictsList.Items.Count > 0)
        {
            notes.Add("Another app may be in the way.");
        }
        else if (total > 0 && attention == 0 && _result is null)
        {
            notes.Add("Orlum finds most devices on its own. Plug a new one in, then look again.");
        }
        _scan.Header = DeviceListWording.FoundCount(total);
        _scan.Description = string.Join(" ", notes);
    }

    // ------------------------------------------------------------------ Found, but can't control

    private void OnDevicesChanged(object? sender, NotifyCollectionChangedEventArgs e) => Refresh();

    private void OnRefreshed(object? sender, EventArgs e) => Refresh();

    private void OnDescriptorsChanged(object? sender, string deviceId) => Refresh();

    private void OnCapabilitiesChanged(object? sender, EventArgs e)
    {
        Refresh();
        LoadPacks();
        CheckConflictsAsync().SafeFireAndForget("Checking for other lighting apps");
    }

    private void OnDeviceChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName is nameof(DeviceItem.Summary))
        {
            Refresh();
        }
    }

    private void Refresh()
    {
        if (_scanning)
        {
            return; // the result is shown once the scan is over
        }
        RebuildAttention();
        UpdateScan();
        LoadPacks();
    }

    private void RebuildAttention()
    {
        var devices = App.Store.Devices.ToList();
        foreach (var d in devices.Where(d => _watched.Add(d)))
        {
            d.PropertyChanged += OnDeviceChanged;
        }

        var found = new List<(DeviceItem Device, DeviceTrouble Trouble)>();
        foreach (var d in devices)
        {
            if (DeviceWording.IsAsleep(d.Status, d.Kind, d.Id))
            {
                continue; // asleep is fine
            }
            if (d.Summary.SwitchedOff && d.Status == DeviceStatus.Unsupported)
            {
                continue; // switched off on purpose; its page switches it on again
            }
            if (d.Status != DeviceStatus.Ok)
            {
                found.Add((d, DeviceListWording.Trouble(d.Kind, d.Status)));
                continue;
            }
            var plan = DeviceSectionPlanner.Plan(d.Summary, App.Capabilities.HasProperties,
                App.Properties.GetValues(d.Id), App.Properties.GetUnavailable(d.Id));
            if (plan.Mode != DevicePageMode.Controls)
            {
                found.Add((d, DeviceListWording.Trouble(d.Kind, DeviceStatus.Unsupported)));
            }
        }

        // Rebuild only when something changed, so an open expander stays open.
        var signature = string.Join("|", found.Select(f => $"{f.Device.Id}:{f.Device.Name}:{f.Device.Status}:{f.Device.Hint}:{f.Trouble.What}"));
        if (signature == _attentionSignature)
        {
            return;
        }
        _attentionSignature = signature;
        _attentionList.Items.Clear();
        foreach (var (d, trouble) in found)
        {
            _attentionList.Items.Add(AttentionRow(d, trouble));
        }
        _attention.Visibility = found.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
    }

    private static FrameworkElement AttentionRow(DeviceItem d, DeviceTrouble trouble)
    {
        var glyph = NavigationModel.KindGlyph(d.Kind);
        var open = SettingsRow.Link("Open its page", null, null, () => App.Shell.OpenDevice(d));
        if (string.IsNullOrWhiteSpace(d.Hint))
        {
            return SettingsRow.Link(d.Name, trouble.Sentence, glyph, () => App.Shell.OpenDevice(d));
        }
        // What the service said is technical: it stays inside, for whoever wants it.
        return new SettingsExpanderRow
        {
            Header = d.Name,
            Description = trouble.Sentence,
            Glyph = glyph,
            Items = [DetailsRow("What Orlum was told", d.Hint!), open],
        };
    }

    // ------------------------------------------------------------------ Apps that get in the way

    private async Task CheckConflictsAsync()
    {
        if (_checking)
        {
            return;
        }
        if (!App.Capabilities.Has(Capabilities.DiagnosticsConflicts) || App.Connection.Client is not { IsConnected: true } client)
        {
            _conflicts = null;
            _conflictsError = null;
            RebuildConflicts();
            return;
        }
        _checking = true;
        try
        {
            _conflicts = await client.GetConflictsAsync(NavigationToken);
            _conflictsError = null;
        }
        catch (OrlumException ex) when (ex.Code == ErrorCodes.Unsupported)
        {
            _conflicts = null;
            _conflictsError = null;
        }
        catch (OrlumException ex)
        {
            _conflicts = null;
            _conflictsError = string.IsNullOrWhiteSpace(ex.Hint) ? ex.Message : $"{ex.Message} {ex.Hint}";
        }
        finally
        {
            _checking = false;
        }
        RebuildConflicts();
        if (!_scanning)
        {
            UpdateScan();
        }
    }

    private void RebuildConflicts()
    {
        _conflictsList.Items.Clear();
        if (_conflictsError is not null)
        {
            _conflictsList.Items.Add(new SettingsRow
            {
                Header = "Couldn't check for other lighting apps",
                Description = "Look again to try once more.",
                Glyph = Glyphs.Warning,
            });
        }
        else if (_conflicts is { } c)
        {
            if (c.Software is not null || c.DynamicLighting is not null)
            {
                foreach (var sw in c.Software ?? [])
                {
                    _conflictsList.Items.Add(SoftwareRow(sw));
                }
                if (c.DynamicLighting is { } dl && string.Equals(dl.State, "enabled", StringComparison.OrdinalIgnoreCase))
                {
                    _conflictsList.Items.Add(DynamicLightingRow(dl));
                }
            }
            else
            {
                foreach (var entry in c.Conflicts)
                {
                    var name = string.IsNullOrWhiteSpace(entry.Name) ? "Another lighting app" : entry.Name;
                    _conflictsList.Items.Add(new SettingsRow
                    {
                        Header = name,
                        Description = "Close it so Orlum can control your devices.",
                        Glyph = Glyphs.Warning,
                    });
                }
            }
        }
        _conflictsSection.Visibility = _conflictsList.Items.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
    }

    private static string Affected(IReadOnlyList<string> ids)
    {
        var names = ids.Select(id => App.Store.FindDevice(id)?.Name).OfType<string>().Distinct().ToList();
        return names.Count switch
        {
            0 => "your devices",
            1 => names[0],
            _ => $"{string.Join(", ", names.Take(names.Count - 1))} and {names[^1]}",
        };
    }

    private static FrameworkElement SoftwareRow(SoftwareConflict sw)
    {
        var name = string.IsNullOrWhiteSpace(sw.Name) ? "Another lighting app" : sw.Name;
        var description = $"It can hold on to {Affected(sw.AffectedDevices)}. Close it, also from the notification area, then look again.";
        var running = sw.Processes.Concat(sw.Services).Distinct(StringComparer.OrdinalIgnoreCase).ToList();
        if (running.Count == 0)
        {
            return new SettingsRow { Header = name, Description = description, Glyph = Glyphs.Warning };
        }
        return new SettingsExpanderRow
        {
            Header = name,
            Description = description,
            Glyph = Glyphs.Warning,
            Items = [DetailsRow("What's running", string.Join(", ", running))],
        };
    }

    private static SettingsRow DynamicLightingRow(DynamicLightingConflict dl)
    {
        var open = new HyperlinkButton { Content = "Open Windows settings", NavigateUri = new Uri("ms-settings:personalization-lighting") };
        AutomationProperties.SetName(open, "Open Dynamic Lighting in Windows settings");
        return new SettingsRow
        {
            Header = "Windows Dynamic Lighting",
            Description = $"It's turned on and can take over {Affected(dl.AffectedDevices)}. Turn it off in Windows settings.",
            Glyph = Glyphs.Warning,
            Content = open,
        };
    }

    // ------------------------------------------------------------------ Help

    private static List<object> BuildNotListedSteps() =>
    [
        new SettingsRow
        {
            Header = "Plug it in again",
            Description = "Unplug it, wait a few seconds and plug it back in, straight into the PC rather than a hub.",
        },
        new SettingsRow
        {
            Header = "Wireless? Check its receiver",
            Description = "Make sure the receiver is plugged in and the device is switched on and charged.",
        },
        new SettingsRow
        {
            Header = "Close other lighting apps",
            Description = "Apps from the device's maker can hold on to it. Close them, then look again.",
        },
        new SettingsRow
        {
            Header = "Still not listed?",
            Description = "Orlum may not know your device yet. Ask for support for it below.",
        },
    ];

    private static List<object> BuildSupportSteps()
    {
        var items = new List<object>();
        if (SupportCliLocator.IsCliInstalled())
        {
            items.Add(new SettingsRow
            {
                Header = "Run these in a terminal, one after the other",
                Description = "Personal details and serial numbers are removed for you.",
            });
            foreach (var (label, command) in SupportCommands)
            {
                items.Add(CommandRow(label, command));
            }
        }
        var guide = new HyperlinkButton { Content = "Open the guide", NavigateUri = new Uri(SupportCliLocator.DeviceSupportGuideUrl) };
        AutomationProperties.SetName(guide, "Open the device support guide");
        items.Add(new SettingsRow
        {
            Header = "Device support guide",
            Description = "Every step explained, on GitHub",
            Content = guide,
        });
        return items;
    }

    private static SettingsRow CommandRow(string label, string command)
    {
        var text = new TextBlock
        {
            Text = command,
            FontFamily = new FontFamily("Cascadia Mono, Consolas"),
            FontSize = 12,
            IsTextSelectionEnabled = true,
            TextWrapping = TextWrapping.Wrap,
            Margin = new Thickness(0, 2, 0, 0),
        };
        ThemeBrushes.Bind(text, TextBlock.ForegroundProperty, Res.Brush.TextSecondary);
        var copy = new Button { Content = "Copy", MinWidth = 80 };
        AutomationProperties.SetName(copy, $"Copy: {command}");
        AutomationProperties.SetHelpText(copy, label);
        copy.Click += (_, _) =>
        {
            var package = new DataPackage();
            package.SetText(command);
            Clipboard.SetContent(package);
            copy.Content = "Copied";
            App.Shell.Announce("Copied");
        };
        var row = new SettingsRow { Header = label, Description = text, Content = copy };
        AutomationProperties.SetHelpText(row, command);
        return row;
    }

    /// <summary>A row with technical text people may want to read or copy.</summary>
    private static SettingsRow DetailsRow(string title, string text)
    {
        var body = new TextBlock { Text = text, IsTextSelectionEnabled = true, TextWrapping = TextWrapping.Wrap, Margin = new Thickness(0, 2, 0, 0) };
        ThemeBrushes.Bind(body, TextBlock.ForegroundProperty, Res.Brush.TextSecondary);
        var row = new SettingsRow { Header = title, Description = body };
        AutomationProperties.SetHelpText(row, text);
        return row;
    }
}
