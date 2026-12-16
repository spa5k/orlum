// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Controls;
using Orlum.App.Services;
using Orlum.App.Views.Sections;
using Orlum.Client;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;

namespace Orlum.App.Views;

/// <summary>
/// The Headset page layout (design sample "Headset B top, C bottom"): a smaller picture with what the headset is doing
/// beside it (battery, microphone) and quick buttons; under it the settings in tabs (Sound, Microphone, Lights, Power)
/// next to the lights panel. The Microphone tab can test a microphone with a live level. Only what the headset reports
/// is shown, and no equalizer.
/// </summary>
public sealed partial class DevicePage
{
    private const string HeadsetShape = "shapes/headset-gaming";
    private const string TabSound = "sound";
    private const string TabMicrophone = "microphone";
    private const string TabLights = "lights";
    private const string TabPower = "power";

    private bool IsHeadset => _kind == DeviceKinds.Headset;

    // Built per page build (BuildHeadset); cleared by DisposeHeadset.
    private bool _headsetBuilt;
    private string _headsetTab = TabSound;
    private SelectorBar? _tabBar;
    private ContentControl? _tabHost;
    private readonly Dictionary<string, FrameworkElement> _tabPages = new(StringComparer.Ordinal);
    private readonly Dictionary<string, string> _sectionTabs = new(StringComparer.OrdinalIgnoreCase);
    private MicLevelMeter? _micMeter;
    private bool _heroLayoutHooked;
    private void DisposeHeadset()
    {
        _micMeter?.Stop();
        _micMeter = null;
        _tabBar = null;
        _tabHost = null;
        _tabPages.Clear();
        _sectionTabs.Clear();
        _headsetBuilt = false;
        HeroSide.Content = null;
    }

    // ------------------------------------------------------------------ layout

    private void BuildHeadset(DevicePagePlan plan)
    {
        DisposeMouse();
        _headsetBuilt = true;
        var device = _device!;
        Art.ShowCallouts = false;
        HeroSide.Content = BuildHeadsetFacts(device);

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
            _lighting = new LightingSection(device, Art.ZoneNames);
            tabs.Add((TabLights, "Lights", _lighting.Element));
            _sectionTabs["lighting"] = TabLights;
        }
        var more = new StackPanel();
        var moreTitle = (string?)null;
        foreach (var section in plan.Sections.Where(s => s.Kind is not (DeviceSectionKind.Audio or DeviceSectionKind.Microphone or DeviceSectionKind.Lighting or DeviceSectionKind.Battery)))
        {
            moreTitle ??= PropertySections.SectionTitle(section.Kind, _kind);
            foreach (var built in PropertySections.Build(section, device.Id, _kind, _sectionBindings))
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
            PageLayout.RegisterSection(key, title, page);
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
                ShowHeadsetTab(key);
            }
        };
        if (tabs.Count > 0)
        {
            Sections.Children.Add(_tabBar);
        }

        var side = BuildDeviceSide(device, () => SelectHeadsetTab(TabLights), battery: false);
        Sections.Children.Add(SideBySide(_tabHost, side));
        SelectHeadsetTab(tabs.Any(t => t.Key == _headsetTab) ? _headsetTab : tabs.FirstOrDefault().Key);
        UpdateSidePanel();
    }

    private void SelectHeadsetTab(string? key)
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
            _tabBar.SelectedItem = item; // raises SelectionChanged → ShowHeadsetTab
        }
        else
        {
            ShowHeadsetTab(key);
        }
    }

    private void ShowHeadsetTab(string key)
    {
        if (_tabHost is null || !_tabPages.TryGetValue(key, out var page))
        {
            return;
        }
        if (key != TabMicrophone)
        {
            _micMeter?.Stop();
        }
        _headsetTab = key;
        _tabHost.Content = page;
    }

    /// <summary>A section inside a tab (search, "More lighting options"): open its tab, then scroll to it.</summary>
    public override bool NavigateToSection(string section)
    {
        if (_headsetBuilt && (_sectionTabs.TryGetValue(section, out var tab) || _tabPages.ContainsKey(tab = section)))
        {
            SelectHeadsetTab(tab);
            DispatcherQueue.TryEnqueue(() => _tabBar?.StartBringIntoView(new BringIntoViewOptions { VerticalAlignmentRatio = 0.1, AnimationDesired = PreviewTimer.AnimationsEnabled }));
            return true;
        }
        return base.NavigateToSection(section);
    }

    /// <summary>Picture and facts side by side on wide windows; the facts under the picture on narrow ones.</summary>
    private void ApplyHeroLayout()
    {
        var headset = _headsetBuilt || _gpuBuilt; // pages with facts beside the picture
        HeroSide.Visibility = headset ? Visibility.Visible : Visibility.Collapsed;
        if (!_heroLayoutHooked)
        {
            _heroLayoutHooked = true;
            HeroRow.SizeChanged += (_, _) => ApplyHeroLayout();
        }
        var wide = !headset || HeroRow.ActualWidth == 0 || HeroRow.ActualWidth >= 640;
        if (HeroRow.RowDefinitions.Count == 0)
        {
            HeroRow.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            HeroRow.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        }
        HeroRow.ColumnDefinitions[0].Width = headset && wide ? GridLength.Auto : new GridLength(1, GridUnitType.Star);
        HeroRow.ColumnDefinitions[1].Width = headset && wide ? new GridLength(1, GridUnitType.Star) : new GridLength(0);
        HeroRow.ColumnSpacing = headset && wide ? 36 : 0;
        HeroRow.RowSpacing = headset && !wide ? 16 : 0;
        Grid.SetColumn(HeroSide, wide ? 1 : 0);
        Grid.SetRow(HeroSide, wide ? 0 : 1);
        Art.Margin = headset && wide ? new Thickness(12, 0, 0, 0) : new Thickness(0);
    }

    // ------------------------------------------------------------------ beside the picture

    /// <summary>Battery, sound style and microphone in big words, then quick buttons. Each only when the headset reports it.</summary>
    private FrameworkElement BuildHeadsetFacts(DeviceItem device)
    {
        var id = device.Id;
        var facts = new List<FrameworkElement>();

        if (App.Properties.GetEntry(id, PropertyIds.BatteryLevel) is { } level)
        {
            var charging = App.Properties.GetEntry(id, PropertyIds.BatteryCharging);
            var (block, value, note) = Fact("BATTERY");
            void Update()
            {
                var isCharging = charging?.BoolValue == true;
                value.Text = level.Reading ?? "Unknown";
                note.Text = isCharging ? "Charging" : level.NumberValue is < 15 ? "Low. Charge it soon." : charging is not null ? "Not charging" : "";
                AutomationProperties.SetName(block, $"Battery {value.Text}{(note.Text.Length > 0 ? $", {note.Text.ToLowerInvariant()}" : "")}");
            }
            _sectionBindings.Track(level, Update);
            if (charging is not null)
            {
                _sectionBindings.Track(charging, Update);
            }
            facts.Add(block);
            PageLayout.RegisterSection("battery", "Battery", block);
        }

        var mute = App.Properties.GetEntry(id, PropertyIds.MicMute);
        var gain = App.Properties.GetEntry(id, PropertyIds.MicGain);
        if (mute is not null || gain is not null)
        {
            var (block, value, note) = Fact("MICROPHONE");
            void Update()
            {
                var muted = mute?.BoolValue == true;
                value.Text = muted ? "Muted" : mute is not null ? "On" : gain!.DisplayValue;
                note.Text = gain is { HasValue: true } && mute is not null ? $"Volume {gain.DisplayValue}" : "";
                AutomationProperties.SetName(block, $"Microphone {value.Text}{(note.Text.Length > 0 ? $", {note.Text.ToLowerInvariant()}" : "")}");
            }
            if (mute is not null)
            {
                _sectionBindings.Track(mute, Update);
            }
            if (gain is not null)
            {
                _sectionBindings.Track(gain, Update);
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
            _sectionBindings.Track(mute, () => b.Content = mute.BoolValue == true ? "Unmute microphone" : "Mute microphone");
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
            _sectionBindings.Track(hear, () => t.IsChecked = hear.BoolValue == true);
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
                    SelectHeadsetTab(TabMicrophone);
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

    internal static (StackPanel Block, TextBlock Value, TextBlock Note) Fact(string label)
    {
        var l = new TextBlock { Text = label, Style = S("LsSmallTextStyle"), FontWeight = Microsoft.UI.Text.FontWeights.SemiBold };
        ThemeBrushes.Bind(l, TextBlock.ForegroundProperty, "LsTextTertiaryBrush");
        AutomationProperties.SetAccessibilityView(l, Microsoft.UI.Xaml.Automation.Peers.AccessibilityView.Raw);
        var value = new TextBlock { Style = S("LsBigNumberTextStyle"), TextTrimming = TextTrimming.CharacterEllipsis, Margin = new Thickness(0, 2, 0, 0) };
        var note = new TextBlock { Style = S("LsCaptionTextStyle"), TextTrimming = TextTrimming.CharacterEllipsis };
        ThemeBrushes.Bind(note, TextBlock.ForegroundProperty, "LsTextSecondaryBrush");
        var block = new StackPanel();
        block.Children.Add(l);
        block.Children.Add(value);
        block.Children.Add(note);
        return (block, value, note);
    }

    // ------------------------------------------------------------------ tabs

    private static bool IsEqualizer(string id) =>
        id == PropertyIds.AudioEqPreset || id.StartsWith("audio.eq.", StringComparison.Ordinal);

    private FrameworkElement MicrophoneTab(DeviceItem device, List<PropertyEntry> mic, List<PropertyEntry> sidetone)
    {
        var page = new StackPanel { Spacing = 12 };
        _micMeter = new MicLevelMeter
        {
            PreferredNames = new[] { device.Name, device.Vendor, device.Summary.Model }.Where(s => !string.IsNullOrWhiteSpace(s)).Select(s => s!).ToList(),
        };
        page.Children.Add(Surface(_micMeter, new Thickness(20, 18, 20, 20)));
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

    private FrameworkElement Rows(string name, List<PropertyEntry> entries)
    {
        var group = new SettingsGroup();
        AutomationProperties.SetName(group, name);
        foreach (var e in entries)
        {
            group.Items.Add(PropertySections.Row(e, _kind, _sectionBindings));
        }
        return group;
    }
}
