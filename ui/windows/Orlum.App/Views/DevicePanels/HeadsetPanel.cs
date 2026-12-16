// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Controls;
using Orlum.App.Models;
using Orlum.App.Services;
using Orlum.App.Views.Sections;
using Orlum.Client;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;

namespace Orlum.App.Views.DevicePanels;

/// <summary>
/// Headsets, microphones and speakers, laid out like a sound device's page in Windows Settings (System › Sound ›
/// a device): plain groups of cards. "Sound" has what the device plays, "Microphone" (on a microphone: "Your voice")
/// the microphone volume with its mute button (on a microphone a switch of its own), "Hear my voice" and "Test my microphone", then the lights and "Power".
/// Only what the device reports is shown, and never the equalizer. A headset that only reports its battery (and its
/// link, which the header already shows) gets a page that leads with the battery instead, and the header leaves the
/// battery out.
/// </summary>
internal sealed class HeadsetPanel : DevicePanel
{
    private const string HeadsetShape = "shapes/headset-gaming";
    private const string MicGlyph = "";
    private const string MicOffGlyph = "";
    private const string VolumeGlyph = "";
    private const string HeadphoneGlyph = "";
    private const string TestGlyph = "";
    private const string SwitchGlyph = "";

    private MicLevelMeter? _meter;
    private bool _batteryLeads;

    public HeadsetPanel(DevicePanelContext context)
        : base(context)
    {
    }

    public override string? CatalogShape(CatalogDevice catalog) => Kind == DeviceKinds.Headset ? HeadsetShape : null;

    public override bool ShowsHeaderBattery => !_batteryLeads;

    private PropertyEntry? Entry(string propertyId) => App.Properties.GetEntry(Device.Id, propertyId);

    private static bool IsEqualizer(string id) =>
        id == PropertyIds.AudioEqPreset || id.StartsWith("audio.eq.", StringComparison.Ordinal);

    /// <summary>Ids this page lays out itself (or leaves out on purpose: the header shows battery and connection).</summary>
    private static bool IsOwn(string id) =>
        id.StartsWith("battery.", StringComparison.Ordinal)
        || id.StartsWith("connection.", StringComparison.Ordinal)
        || id.StartsWith("audio.sidetone", StringComparison.Ordinal)
        || IsEqualizer(id)
        || id is PropertyIds.MicGain or PropertyIds.MicMute or PropertyIds.MicMonitor or PropertyIds.PowerAutoOffMinutes
            or MuteButton.PropertyId;

    protected override bool Build(DevicePagePlan plan)
    {
        List<PropertyEntry> Entries(params DeviceSectionKind[] kinds) => plan.Sections
            .Where(s => kinds.Contains(s.Kind))
            .SelectMany(s => s.Properties)
            .Select(p => Entry(p.Id))
            .OfType<PropertyEntry>()
            .ToList();

        var soundExtras = Entries(DeviceSectionKind.Audio).Where(e => !IsOwn(e.Id)).ToList();
        var micExtras = Entries(DeviceSectionKind.Microphone).Where(e => !IsOwn(e.Id)).ToList();
        var powerExtras = Entries(DeviceSectionKind.Power).Where(e => !IsOwn(e.Id)).ToList();
        var hasLighting = plan.Sections.Any(s => s.Kind == DeviceSectionKind.Lighting);
        var others = plan.Sections.Where(s => s.Kind is not (DeviceSectionKind.Lighting or DeviceSectionKind.Battery
            or DeviceSectionKind.Connection or DeviceSectionKind.Status or DeviceSectionKind.Audio
            or DeviceSectionKind.Microphone or DeviceSectionKind.Power)).ToList();

        var gain = Entry(PropertyIds.MicGain);
        var mute = Entry(PropertyIds.MicMute);
        var sidetone = Entry(PropertyIds.AudioSidetone);
        var sidetoneLevel = Entry(PropertyIds.AudioSidetoneLevel);
        // "Hear my voice" is one setting to the user: the headset's sidetone, else the microphone's own monitoring.
        var hear = sidetone ?? Entry(PropertyIds.MicMonitor);
        var autoOff = Entry(PropertyIds.PowerAutoOffMinutes);

        var micRows = new List<FrameworkElement>();
        // On a microphone being on or off comes first; elsewhere it is a button beside the volume.
        var ownSwitch = Kind == DeviceKinds.Microphone && mute is { Spec.IsWritable: true, Spec.Type: PropertyType.Bool };
        if (ownSwitch)
        {
            micRows.Add(MicrophoneSwitchRow(mute!, Entry(MuteButton.PropertyId)));
        }
        if (gain is not null || (mute is not null && !ownSwitch))
        {
            micRows.Add(VolumeRow(gain, ownSwitch ? null : mute));
        }
        if (hear is not null || sidetoneLevel is not null)
        {
            micRows.Add(HearMyVoiceRow(hear, sidetoneLevel));
        }
        if (gain is not null || mute is not null)
        {
            micRows.AddRange(TestRows());
        }
        micRows.AddRange(micExtras.Select(e => (FrameworkElement)PropertySections.Row(e, Kind, Context.Bindings)));

        var powerRows = new List<FrameworkElement>();
        if (autoOff is not null)
        {
            powerRows.Add(AutoOffRow(autoOff));
        }
        powerRows.AddRange(powerExtras.Select(e => (FrameworkElement)PropertySections.Row(e, Kind, Context.Bindings)));

        // Nothing to set: the battery is what this page is for.
        var level = Entry(PropertyIds.BatteryLevel);
        _batteryLeads = level is not null && soundExtras.Count == 0 && micRows.Count == 0 && powerRows.Count == 0
            && !hasLighting && others.Count == 0;
        if (_batteryLeads)
        {
            Group("battery", "Battery", [BatteryCard(level!)]);
        }
        if (soundExtras.Count > 0)
        {
            Group("audio", "Sound", soundExtras.Select(e => (FrameworkElement)PropertySections.Row(e, Kind, Context.Bindings)).ToList());
        }
        if (micRows.Count > 0)
        {
            Group("microphone", Kind == DeviceKinds.Microphone ? "Your voice" : "Microphone", micRows);
        }
        if (hasLighting)
        {
            Context.AddLighting();
        }
        if (powerRows.Count > 0)
        {
            Group("power", "Power", powerRows);
        }
        foreach (var section in others)
        {
            foreach (var built in PropertySections.Build(section, Device.Id, Kind, Context.Bindings))
            {
                Context.AddTo(Context.Sections, built);
            }
        }
        return true;
    }

    /// <summary>A heading and its cards, registered for search.</summary>
    private void Group(string key, string title, IReadOnlyList<FrameworkElement> rows)
    {
        var panel = new StackPanel();
        panel.Children.Add(new SectionHeader { Title = title });
        var group = new SettingsGroup();
        AutomationProperties.SetName(group, title);
        foreach (var r in rows)
        {
            group.Items.Add(r);
        }
        panel.Children.Add(group);
        Context.AddTo(Context.Sections, new BuiltSection(key, title, panel));
    }

    // ------------------------------------------------------------------ battery

    /// <summary>The level in big words with what it means, or the last level known while the device is off.</summary>
    private Border BatteryCard(PropertyEntry level)
    {
        var charging = Entry(PropertyIds.BatteryCharging);
        var link = Entry(PropertyIds.ConnectionLink);
        var icon = new FontIcon { FontSize = 32, VerticalAlignment = VerticalAlignment.Center };
        AutomationProperties.SetAccessibilityView(icon, AccessibilityView.Raw);
        var value = new TextBlock { FontSize = 28, FontWeight = Microsoft.UI.Text.FontWeights.SemiBold, TextWrapping = TextWrapping.NoWrap };
        ThemeBrushes.Bind(value, TextBlock.ForegroundProperty, Res.Brush.TextPrimary);
        var meaning = UiFactory.Caption();
        meaning.TextWrapping = TextWrapping.Wrap;
        var words = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
        words.Children.Add(value);
        words.Children.Add(meaning);
        var grid = new Grid { ColumnSpacing = 20 };
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.Children.Add(icon);
        Grid.SetColumn(words, 1);
        grid.Children.Add(words);
        var card = UiFactory.Surface(grid, new Thickness(20, 16, 20, 16));
        AutomationProperties.SetAccessibilityView(value, AccessibilityView.Raw);
        AutomationProperties.SetAccessibilityView(meaning, AccessibilityView.Raw);

        var low = false;
        void Paint() => icon.Foreground = ThemeBrushes.Resolve(icon, low ? Res.Brush.Warn : Res.Brush.TextPrimary);
        icon.Loaded += (_, _) => Paint();
        icon.ActualThemeChanged += (_, _) => Paint();

        void Update()
        {
            var off = link?.EnumValue == DeviceWording.LinkDown;
            var isCharging = !off && charging?.BoolValue == true;
            var now = level.Reading is null ? null : level.NumberValue;
            double? last = level.LastValue is { ValueKind: System.Text.Json.JsonValueKind.Number } l ? l.GetDouble() : null;
            var age = level.LastReadAt is { } at ? DeviceWording.Age(at, DateTimeOffset.Now) : null;
            var (shown, says) = SoundWording.Battery(now, isCharging, off, last, age, NavigationModel.KindNoun(Kind));
            value.Text = shown;
            meaning.Text = says;
            icon.Glyph = DeviceHeader.BatteryGlyph(now ?? last, isCharging);
            low = now is < 15 && !isCharging;
            Paint();
            AutomationProperties.SetName(card, $"Battery {shown}. {says}");
        }
        Context.Bindings.Track(level, Update);
        if (charging is not null)
        {
            Context.Bindings.Track(charging, Update);
        }
        if (link is not null)
        {
            Context.Bindings.Track(link, Update);
        }
        return card;
    }

    // ------------------------------------------------------------------ microphone

    /// <summary>
    /// A microphone's own switch: on, or muted. A mute by the button on the microphone (<paramref name="button"/>) shows
    /// as muted too, and only that button can undo it.
    /// </summary>
    private SettingsRow MicrophoneSwitchRow(PropertyEntry mute, PropertyEntry? button)
    {
        var toggle = new ToggleSwitch { OnContent = "On", OffContent = "Muted", MinWidth = 0 };
        AutomationProperties.SetName(toggle, "Microphone");
        var row = new SettingsRow { Header = "Microphone", Glyph = MicGlyph, Content = toggle, Tag = mute.Id };
        var updating = false;
        void Update()
        {
            var muted = mute.BoolValue == true;
            var onDevice = button?.BoolValue == true;
            updating = true;
            toggle.IsOn = !muted && !onDevice;
            updating = false;
            toggle.IsEnabled = muted || !onDevice;
            row.Description = SoundWording.SwitchWords(muted, button is not null, button?.BoolValue);
            row.Glyph = muted || onDevice ? MicOffGlyph : MicGlyph;
        }
        Context.Bindings.Track(mute, Update);
        if (button is not null)
        {
            Context.Bindings.Track(button, Update);
        }
        toggle.Toggled += (_, _) =>
        {
            if (!updating)
            {
                App.Properties.SetProperty(Device.Id, mute.Id, !toggle.IsOn);
            }
        };
        return row;
    }

    /// <summary>
    /// "Microphone volume" as Windows shows a volume: the mute button, the value and the slider. Without a volume it is
    /// the mute switch alone; a mute the app can't change is said in the description.
    /// </summary>
    private SettingsRow VolumeRow(PropertyEntry? gain, PropertyEntry? mute)
    {
        var canMute = mute is { Spec.IsWritable: true, Spec.Type: PropertyType.Bool };
        if (gain is not { Spec.IsWritable: true, Spec.Min: not null, Spec.Max: not null })
        {
            // No volume to slide: the volume as text, or only the mute.
            if (gain is not null)
            {
                return PropertySections.Row(gain, Kind, Context.Bindings);
            }
            var row = PropertySections.Row(mute!, Kind, Context.Bindings);
            return row;
        }

        var spec = gain.Spec;
        var step = spec.Step is > 0 ? spec.Step.Value : 1;
        var (panel, slider, value) = UiFactory.ValueSlider("Microphone volume", spec.Min!.Value, spec.Max!.Value, step);
        var volume = new SettingsRow { Header = "Microphone volume", Glyph = mute is null ? VolumeGlyph : MicGlyph, Content = panel, Tag = gain.Id };
        Button? muteButton = null;
        if (canMute)
        {
            var glyph = new FontIcon { FontSize = 16 };
            muteButton = new Button { Content = glyph, Width = 36, Height = 32, Padding = new Thickness(0), VerticalAlignment = VerticalAlignment.Center };
            muteButton.Click += (_, _) =>
            {
                var muted = mute!.BoolValue == true;
                App.Properties.SetProperty(Device.Id, mute.Id, !muted);
                App.Shell.Announce(muted ? "Microphone on" : "Microphone muted");
            };
            panel.Children.Insert(0, muteButton);
            void ShowMute(bool muted)
            {
                glyph.Glyph = muted ? MicOffGlyph : MicGlyph;
                var name = muted ? "Unmute microphone" : "Mute microphone";
                AutomationProperties.SetName(muteButton, name);
                ToolTipService.SetToolTip(muteButton, name);
            }
            ShowMute(mute!.BoolValue == true);
            Context.Bindings.Track(mute, () => ShowMute(mute.BoolValue == true));
        }
        if (mute is not null)
        {
            Context.Bindings.Track(mute, () =>
            {
                var muted = mute.BoolValue == true;
                volume.Description = SoundWording.MuteWords(muted, canMute, Kind)!;
                volume.Glyph = muted ? MicOffGlyph : MicGlyph;
            });
        }

        var updating = false;
        Context.Bindings.Track(gain, () =>
        {
            updating = true;
            if (gain.NumberValue is { } v)
            {
                slider.Value = v;
            }
            updating = false;
            value.Text = gain.HasValue ? gain.DisplayValue : "";
        });
        slider.ValueChanged += (_, e) =>
        {
            if (updating)
            {
                return;
            }
            value.Text = PropertyEntry.FormatDisplay(spec, System.Text.Json.JsonSerializer.SerializeToElement(e.NewValue));
            App.Properties.SetProperty(Device.Id, gain.Id, e.NewValue);
        };
        return volume;
    }

    /// <summary>"Hear my voice": a switch, with "How loud" inside when the device has a level for it.</summary>
    private FrameworkElement HearMyVoiceRow(PropertyEntry? hear, PropertyEntry? level)
    {
        const string Title = "Hear my voice";
        var description = SoundWording.HearMyVoice(Kind);
        object? toggleContent = null;
        if (hear is { Spec.IsWritable: true, Spec.Type: PropertyType.Bool })
        {
            var toggle = new ToggleSwitch { OnContent = "On", OffContent = "Off", MinWidth = 0 };
            var updating = false;
            Context.Bindings.Track(hear, () =>
            {
                updating = true;
                toggle.IsOn = hear.BoolValue == true;
                updating = false;
            });
            toggle.Toggled += (_, _) =>
            {
                if (!updating)
                {
                    App.Properties.SetProperty(Device.Id, hear.Id, toggle.IsOn);
                }
            };
            toggleContent = toggle;
        }
        else if (hear is not null)
        {
            var row = PropertySections.Row(hear, Kind, Context.Bindings, titleOverride: Title);
            row.Description = description;
            return row;
        }

        if (level is not { Spec.IsWritable: true, Spec.Min: not null, Spec.Max: not null })
        {
            if (toggleContent is null)
            {
                return PropertySections.Row(level!, Kind, Context.Bindings, titleOverride: Title);
            }
            return new SettingsRow { Header = Title, Description = description, Glyph = HeadphoneGlyph, Content = toggleContent, Tag = hear!.Id };
        }

        var spec = level.Spec;
        var step = spec.Step is > 0 ? spec.Step.Value : 1;
        var (panel, slider, value) = UiFactory.ValueSlider("How loud", spec.Min!.Value, spec.Max!.Value, step);
        var updatingLevel = false;
        Context.Bindings.Track(level, () =>
        {
            updatingLevel = true;
            if (level.NumberValue is { } v)
            {
                slider.Value = v;
            }
            updatingLevel = false;
            value.Text = level.HasValue ? level.DisplayValue : "";
        });
        slider.ValueChanged += (_, e) =>
        {
            if (updatingLevel)
            {
                return;
            }
            value.Text = PropertyEntry.FormatDisplay(spec, System.Text.Json.JsonSerializer.SerializeToElement(e.NewValue));
            App.Properties.SetProperty(Device.Id, level.Id, e.NewValue);
        };
        var howLoud = new SettingsRow { Header = "How loud", Description = "How loud your voice is in the headset", Content = panel, Tag = level.Id };
        var expander = new SettingsExpanderRow
        {
            Header = Title,
            Description = description,
            Glyph = HeadphoneGlyph,
            Content = toggleContent!,
            Items = new List<object> { howLoud },
            Tag = hear?.Id ?? level.Id,
        };
        Context.Register("sidetone", Title, expander);
        return expander;
    }

    /// <summary>
    /// "Test my microphone": the level while the user talks; nothing runs until they press Start test. Under it, which
    /// Windows microphone to test, only when Windows has several and none is named like this device.
    /// </summary>
    private IEnumerable<FrameworkElement> TestRows()
    {
        _meter = new MicLevelMeter
        {
            PreferredNames = new[] { Device.Name, Device.Summary.Model }
                .Where(s => !string.IsNullOrWhiteSpace(s) && !string.Equals(s, NavigationModel.KindTitle(Kind), StringComparison.OrdinalIgnoreCase))
                .Select(s => s!)
                .ToList(),
        };
        var meter = _meter;
        var row = new SettingsRow { Header = "Test my microphone", Description = meter.Status, Glyph = TestGlyph, Content = meter };
        meter.StatusChanged += (_, _) => row.Description = meter.Status;
        var picker = meter.Picker;
        var which = new SettingsRow
        {
            Header = "Microphone to test",
            Glyph = SwitchGlyph,
            Description = $"Windows has no microphone named like this {NavigationModel.KindNoun(Kind)}",
            Content = picker,
            Visibility = picker.Visibility,
        };
        picker.RegisterPropertyChangedCallback(UIElement.VisibilityProperty, (_, _) => which.Visibility = picker.Visibility);
        return [row, which];
    }

    // ------------------------------------------------------------------ power

    /// <summary>"Turn off when not used" as a list of times ("Never", "5 minutes", …), as Windows' power settings show it.</summary>
    private FrameworkElement AutoOffRow(PropertyEntry entry)
    {
        var spec = entry.Spec;
        var choices = spec is { IsWritable: true, Type: PropertyType.Number, Min: { } min, Max: { } max }
            ? SoundWording.AutoOffChoices(min, max, spec.Step is > 0 ? spec.Step.Value : 1)
            : null;
        if (choices is null)
        {
            return PropertySections.Row(entry, Kind, Context.Bindings);
        }
        var (title, glyph, _) = PropertySections.Describe(spec, Kind);
        var combo = new ComboBox { MinWidth = 200 };
        foreach (var (_, label) in choices)
        {
            combo.Items.Add(label);
        }
        var updating = false;
        Context.Bindings.Track(entry, () =>
        {
            updating = true;
            combo.SelectedIndex = entry.NumberValue is { } v
                ? choices.Select((c, i) => (Distance: Math.Abs(c.Minutes - v), i)).MinBy(c => c.Distance).i
                : -1;
            updating = false;
        });
        combo.SelectionChanged += (_, _) =>
        {
            if (!updating && combo.SelectedIndex >= 0)
            {
                App.Properties.SetProperty(Device.Id, entry.Id, choices[combo.SelectedIndex].Minutes);
            }
        };
        return new SettingsRow { Header = title, Glyph = glyph, Content = combo, Tag = entry.Id };
    }

    protected override void Dispose(bool disposing)
    {
        if (disposing)
        {
            _meter?.Stop();
        }
        base.Dispose(disposing);
    }
}
