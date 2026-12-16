// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Controls;
using Orlum.App.Models;
using Orlum.App.Services;
using Orlum.App.Views.Sections;
using Orlum.Client;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;

namespace Orlum.App.Views.DevicePanels;

/// <summary>
/// The Headset page layout (design sample "Headset B top, C bottom"): a smaller picture with what the headset is doing
/// beside it (battery, microphone) and quick buttons; under it the settings in tabs (Sound, Microphone, Lights, Power)
/// next to the lights panel. The Microphone tab can test a microphone with a live level. Only what the headset reports
/// is shown, and no equalizer.
/// </summary>
internal sealed class HeadsetPanel : DevicePanel
{
    public const string TabSound = "sound";
    private const string Shape = "shapes/headset-gaming";
    private const string TabMicrophone = "microphone";
    private const string TabLights = "lights";
    private const string TabPower = "power";

    private readonly Dictionary<string, FrameworkElement> _tabPages = new(StringComparer.Ordinal);
    private readonly Dictionary<string, string> _sectionTabs = new(StringComparer.OrdinalIgnoreCase);
    private SelectorBar? _tabBar;
    private ContentControl? _tabHost;
    private MicLevelMeter? _micMeter;
    private DeviceSidePanel? _side;

    public HeadsetPanel(DevicePanelContext context)
        : base(context)
    {
    }

    public override bool FactsBesidePicture => Built;

    public override double ArtHeight => Built ? 230 : 300;

    public override string? CatalogShape(CatalogDevice catalog) => Shape;

    protected override bool Build(DevicePagePlan plan)
    {
        var device = Device;
        Art.ShowCallouts = false;
        Context.HeroSide.Content = BuildFacts(device);

        List<PropertyEntry> Entries(DevicePageSection s) =>
            s.Properties.Select(p => App.Properties.GetEntry(device.Id, p.Id)).OfType<PropertyEntry>().ToList();
        var audio = plan.Sections.Where(s => s.Kind == DeviceSectionKind.Audio).SelectMany(Entries).ToList();
        var sidetone = audio.Where(e => e.Id.StartsWith("audio.sidetone", StringComparison.Ordinal)).ToList();
        var mic = plan.Sections.Where(s => s.Kind == DeviceSectionKind.Microphone).SelectMany(Entries).ToList();

        var tabs = new List<(string Key, string Title, FrameworkElement Page)>();
        // No equalizer on this page: sound styles and bands are left out; other sound settings (volume, …) stay.
        var sound = audio.Except(sidetone).Where(e => !IsEqualizer(e.Id)).ToList();
        if (sound.Count > 0)
        {
            tabs.Add((TabSound, "Sound", Rows("Sound settings", sound)));
            _sectionTabs["audio"] = TabSound;
        }
        if (mic.Count > 0 || sidetone.Count > 0)
        {
            tabs.Add((TabMicrophone, "Microphone", MicrophoneTab(device, mic, sidetone)));
            _sectionTabs["microphone"] = TabMicrophone;
            _sectionTabs["sidetone"] = TabMicrophone;
        }
        if (device.Zones.Count > 0)
        {
            tabs.Add((TabLights, "Lights", Context.CreateLighting().Element));
            _sectionTabs["lighting"] = TabLights;
        }
        var more = new StackPanel();
        var moreTitle = (string?)null;
        foreach (var section in plan.Sections.Where(s => s.Kind is not (DeviceSectionKind.Audio or DeviceSectionKind.Microphone or DeviceSectionKind.Lighting or DeviceSectionKind.Battery)))
        {
            moreTitle ??= PropertySections.SectionTitle(section.Kind, Kind);
            foreach (var built in PropertySections.Build(section, device.Id, Kind, Context.Bindings))
            {
                more.Children.Add(built.Element);
                _sectionTabs[built.Key] = TabPower;
            }
        }
        if (more.Children.Count > 0)
        {
            tabs.Add((TabPower, more.Children.Count == 1 ? moreTitle! : "Power", more));
        }

        foreach (var (key, title, page) in tabs)
        {
            _tabPages[key] = page;
            Context.Register(key, title, page);
        }
        _tabHost = new ContentControl { HorizontalContentAlignment = HorizontalAlignment.Stretch, HorizontalAlignment = HorizontalAlignment.Stretch, IsTabStop = false };
        _tabBar = new SelectorBar { Margin = new Thickness(-12, 20, 0, 0) };
        AutomationProperties.SetName(_tabBar, "Headset settings");
        foreach (var (key, title, _) in tabs)
        {
            _tabBar.Items.Add(new SelectorBarItem { Text = title, Tag = key });
        }
        _tabBar.SelectionChanged += (_, _) =>
        {
            if (_tabBar.SelectedItem is { Tag: string key })
            {
                ShowTab(key);
            }
        };
        if (tabs.Count > 0)
        {
            Context.Sections.Children.Add(_tabBar);
        }

        _side = new DeviceSidePanel(Context, () => SelectTab(TabLights), battery: false);
        Context.Sections.Children.Add(UiFactory.SideBySide(_tabHost, _side.Element));
        var remembered = Context.Memory.HeadsetTab;
        SelectTab(tabs.Any(t => t.Key == remembered) ? remembered : tabs.FirstOrDefault().Key);
        UpdateLook();
        return true;
    }

    public override void UpdateLook() => _side?.Update();

    private void SelectTab(string? key)
    {
        if (_tabBar is null || key is null)
        {
            return;
        }
        var item = _tabBar.Items.FirstOrDefault(i => (string?)i.Tag == key);
        if (item is null)
        {
            return;
        }
        if (!ReferenceEquals(_tabBar.SelectedItem, item))
        {
            _tabBar.SelectedItem = item; // raises SelectionChanged → ShowTab
        }
        else
        {
            ShowTab(key);
        }
    }

    private void ShowTab(string key)
    {
        if (_tabHost is null || !_tabPages.TryGetValue(key, out var page))
        {
            return;
        }
        if (key != TabMicrophone)
        {
            _micMeter?.Stop();
        }
        Context.Memory.HeadsetTab = key;
        _tabHost.Content = page;
    }

    /// <summary>A section inside a tab (search, "More lighting options"): open its tab, then scroll to it.</summary>
    public override bool NavigateToSection(string section)
    {
        if (Built && (_sectionTabs.TryGetValue(section, out var tab) || _tabPages.ContainsKey(tab = section)))
        {
            SelectTab(tab);
            Context.Owner.DispatcherQueue.TryEnqueue(() => _tabBar?.StartBringIntoView(new BringIntoViewOptions { VerticalAlignmentRatio = 0.1, AnimationDesired = PreviewTimer.AnimationsEnabled }));
            return true;
        }
        return false;
    }

    // ------------------------------------------------------------------ beside the picture

    /// <summary>Battery, sound style and microphone in big words, then quick buttons. Each only when the headset reports it.</summary>
    private StackPanel BuildFacts(DeviceItem device)
    {
        var id = device.Id;
        var facts = new List<FrameworkElement>();
        var bindings = Context.Bindings;

        if (App.Properties.GetEntry(id, PropertyIds.BatteryLevel) is { } level)
        {
            var charging = App.Properties.GetEntry(id, PropertyIds.BatteryCharging);
            var (block, value, note) = UiFactory.Fact("BATTERY");
            void Update()
            {
                var isCharging = charging?.BoolValue == true;
                value.Text = level.Reading ?? "Unknown";
                note.Text = isCharging ? "Charging" : level.NumberValue is < 15 ? "Low. Charge it soon." : charging is not null ? "Not charging" : "";
                AutomationProperties.SetName(block, $"Battery {value.Text}{(note.Text.Length > 0 ? $", {note.Text.ToLowerInvariant()}" : "")}");
            }
            bindings.Track(level, Update);
            if (charging is not null)
            {
                bindings.Track(charging, Update);
            }
            facts.Add(block);
            Context.Register("battery", "Battery", block);
        }

        var mute = App.Properties.GetEntry(id, PropertyIds.MicMute);
        var gain = App.Properties.GetEntry(id, PropertyIds.MicGain);
        if (mute is not null || gain is not null)
        {
            var (block, value, note) = UiFactory.Fact("MICROPHONE");
            void Update()
            {
                var muted = mute?.BoolValue == true;
                value.Text = muted ? "Muted" : mute is not null ? "On" : gain!.DisplayValue;
                note.Text = gain is { HasValue: true } && mute is not null ? $"Volume {gain.DisplayValue}" : "";
                AutomationProperties.SetName(block, $"Microphone {value.Text}{(note.Text.Length > 0 ? $", {note.Text.ToLowerInvariant()}" : "")}");
            }
            if (mute is not null)
            {
                bindings.Track(mute, Update);
            }
            if (gain is not null)
            {
                bindings.Track(gain, Update);
            }
            facts.Add(block);
        }

        var factsGrid = new Grid { ColumnSpacing = 24 };
        for (var i = 0; i < facts.Count; i++)
        {
            factsGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            Grid.SetColumn(facts[i], i);
            factsGrid.Children.Add(facts[i]);
        }

        var buttons = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        if (mute is { Spec.IsWritable: true })
        {
            var b = new Button();
            bindings.Track(mute, () => b.Content = mute.BoolValue == true ? "Unmute microphone" : "Mute microphone");
            b.Click += (_, _) =>
            {
                var muted = mute.BoolValue == true;
                App.Properties.SetProperty(id, PropertyIds.MicMute, !muted);
                App.Shell.Announce(muted ? "Microphone on" : "Microphone muted");
            };
            buttons.Children.Add(b);
        }
        var hear = new[] { PropertyIds.MicMonitor, PropertyIds.AudioSidetone }
            .Select(p => App.Properties.GetEntry(id, p))
            .FirstOrDefault(e => e is { Spec.IsWritable: true, Spec.Type: PropertyType.Bool });
        if (hear is not null)
        {
            var t = new ToggleButton { Content = "Hear yourself" };
            ToolTipService.SetToolTip(t, "Your voice in the headset while you talk");
            bindings.Track(hear, () => t.IsChecked = hear.BoolValue == true);
            t.Click += (_, _) =>
            {
                App.Properties.SetProperty(id, hear.Id, t.IsChecked == true);
                App.Shell.Announce(t.IsChecked == true ? "Hear yourself on" : "Hear yourself off");
            };
            buttons.Children.Add(t);
        }
        if (mute is not null || gain is not null)
        {
            var test = new Button { Content = "Test my microphone" };
            test.Click += async (_, _) =>
            {
                try
                {
                    SelectTab(TabMicrophone);
                    if (_micMeter is { } meter)
                    {
                        meter.StartBringIntoView(new BringIntoViewOptions { VerticalAlignmentRatio = 0.3, AnimationDesired = PreviewTimer.AnimationsEnabled });
                        await meter.StartAsync();
                    }
                }
                catch (Exception ex)
                {
                    AppLog.Error("Testing the microphone", ex);
                }
            };
            buttons.Children.Add(test);
        }

        var panel = new StackPanel { Spacing = 22, Margin = new Thickness(0, 8, 0, 8) };
        if (facts.Count > 0)
        {
            panel.Children.Add(factsGrid);
        }
        if (buttons.Children.Count > 0)
        {
            panel.Children.Add(buttons);
        }
        return panel;
    }

    // ------------------------------------------------------------------ tabs

    private static bool IsEqualizer(string id) =>
        id == PropertyIds.AudioEqPreset || id.StartsWith("audio.eq.", StringComparison.Ordinal);

    private StackPanel MicrophoneTab(DeviceItem device, List<PropertyEntry> mic, List<PropertyEntry> sidetone)
    {
        var page = new StackPanel { Spacing = 12 };
        _micMeter = new MicLevelMeter
        {
            PreferredNames = new[] { device.Name, device.Vendor, device.Summary.Model }.Where(s => !string.IsNullOrWhiteSpace(s)).Select(s => s!).ToList(),
        };
        page.Children.Add(UiFactory.Surface(_micMeter, new Thickness(20, 18, 20, 20)));
        // Volume first, then mute and hearing yourself, then anything else the microphone reports.
        static int Order(string id) => id switch
        {
            PropertyIds.MicGain => 0,
            PropertyIds.MicMute => 1,
            PropertyIds.MicMonitor => 2,
            _ when id.StartsWith("audio.sidetone", StringComparison.Ordinal) => 3,
            _ => 4,
        };
        var rows = mic.Concat(sidetone).OrderBy(e => Order(e.Id)).ThenBy(e => e.Id, StringComparer.Ordinal).ToList();
        if (rows.Count > 0)
        {
            page.Children.Add(Rows("Microphone settings", rows));
        }
        return page;
    }

    protected override void Dispose(bool disposing)
    {
        if (disposing)
        {
            _micMeter?.Stop();
            _side?.Dispose();
        }
        base.Dispose(disposing);
    }
}
