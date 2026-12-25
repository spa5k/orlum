// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.ComponentModel;
using System.Globalization;
using Orlum.App.Controls;
using Orlum.App.Services;
using Orlum.Client;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Media;

namespace Orlum.App.Views.Sections;

/// <summary>A built section: its key for navigation and search, its title, and the element to add to the page.</summary>
public sealed record BuiltSection(string Key, string Title, FrameworkElement Element);

/// <summary>
/// Keeps the live bindings of a page's sections (property entries → controls) and removes them when the page
/// rebuilds or leaves. One per page build.
/// </summary>
public sealed class SectionBindings : IDisposable
{
    private readonly List<Action> _cleanup = [];

    /// <summary>Call <paramref name="update"/> now and whenever <paramref name="entry"/> changes.</summary>
    public void Track(PropertyEntry entry, Action update)
    {
        PropertyChangedEventHandler h = (_, _) => update();
        entry.PropertyChanged += h;
        _cleanup.Add(() => entry.PropertyChanged -= h);
        update();
    }

    public void Add(Action cleanup) => _cleanup.Add(cleanup);

    public void Dispose()
    {
        foreach (var c in _cleanup)
        {
            c();
        }
        _cleanup.Clear();
    }
}

/// <summary>
/// Property section views (design D6, task 4.2): one section per property group (battery, connection, pointer,
/// buttons, audio with "Hear my voice" and the equalizer, microphone, power, sensors, fans, "Other settings"), each
/// rendered from the <see cref="PropertySpec"/>s the device reports:
/// <list type="bullet">
/// <item><c>read</c> access → text with its unit (no control).</item>
/// <item><c>bool</c> → a switch.</item>
/// <item>bounded <c>number</c> → a segmented choice when it has at most 8 steps, else a slider.</item>
/// <item><c>enum</c> → a segmented choice for up to 4 options, else a drop-down.</item>
/// </list>
/// Rows for known ids get plain-language names; unknown ids use the daemon's label. <c>persistence: device</c> rows
/// say "Saved on the &lt;device&gt;". Writes go through <see cref="PropertyStore.SetProperty"/> (latest-wins throttle);
/// a rejected write reverts the control (the store restores the value) and the page shows the daemon's message.
/// Every control is named by its row title (UI Automation), sliders expose RangeValue.
/// </summary>
public static class PropertySections
{
    private static Style S(string key) => (Style)Application.Current.Resources[key];

    /// <summary>Build the UI for one section of a device page.</summary>
    public static IReadOnlyList<BuiltSection> Build(DevicePageSection section, string deviceId, string deviceKind, SectionBindings bindings)
    {
        var entries = section.Properties
            .Select(p => App.Properties.GetEntry(deviceId, p.Id))
            .OfType<PropertyEntry>()
            .ToList();
        if (entries.Count == 0)
        {
            return [];
        }
        var key = SectionKey(section.Kind);
        return section.Kind switch
        {
            DeviceSectionKind.Audio => BuildAudio(entries, deviceKind, bindings),
            DeviceSectionKind.Battery => [Group(key, SectionTitle(section.Kind, deviceKind), null, BatteryRows(entries, deviceKind, bindings))],
            // Only devices without lighting get this section, so it says so.
            DeviceSectionKind.Status => [Group(key, section.Title, "Lighting isn't supported on this model.", StatusRows(entries, deviceKind, bindings))],
            _ => [Group(key, SectionTitle(section.Kind, deviceKind), SectionCaption(section.Kind),
                    entries.Select(e => Row(e, deviceKind, bindings)).ToList())],
        };
    }

    /// <summary>Stable section key for navigation and search (<c>battery</c>, <c>pointer</c>, <c>other</c>, …).</summary>
    public static string SectionKey(DeviceSectionKind kind) => kind.ToString().ToLowerInvariant();

    /// <summary>Plain-language section titles.</summary>
    public static string SectionTitle(DeviceSectionKind kind, string deviceKind) => kind switch
    {
        DeviceSectionKind.Audio => "Sound",
        DeviceSectionKind.Power => deviceKind == DeviceKinds.Mouse ? "Sleep" : "Power",
        DeviceSectionKind.Sensors => "Readings",
        DeviceSectionKind.Buttons => "Buttons",
        DeviceSectionKind.Pointer => "Pointer",
        _ => DeviceSectionPlanner.SectionTitle(kind),
    };

    private static string? SectionCaption(DeviceSectionKind kind) => kind switch
    {
        DeviceSectionKind.Buttons => "Pick what each button does. You can also choose a button on the picture.",
        DeviceSectionKind.Sensors => "Live readings. They update every few seconds while this window is open.",
        DeviceSectionKind.Fans => "Live readings from the fans.",
        DeviceSectionKind.Other => "More settings this device reports.",
        _ => null,
    };

    // ------------------------------------------------------------------ section layouts

    private static BuiltSection Group(string key, string title, string? caption, IReadOnlyList<FrameworkElement> rows)
    {
        var panel = new StackPanel();
        panel.Children.Add(new SectionHeader { Title = title, Caption = caption });
        var group = new SettingsGroup();
        AutomationProperties.SetName(group, title);
        foreach (var r in rows)
        {
            group.Items.Add(r);
        }
        panel.Children.Add(group);
        return new BuiltSection(key, title, panel);
    }

    private static IReadOnlyList<BuiltSection> BuildAudio(List<PropertyEntry> entries, string deviceKind, SectionBindings bindings)
    {
        var result = new List<BuiltSection>();
        var sidetone = entries.Where(e => e.Id.StartsWith("audio.sidetone", StringComparison.Ordinal)).ToList();
        var eqPreset = entries.FirstOrDefault(e => e.Id == PropertyIds.AudioEqPreset);
        var bands = entries.Where(e => e.Id.StartsWith("audio.eq.band", StringComparison.Ordinal))
            .OrderBy(e => BandNumber(e.Id)).ToList();
        var rest = entries.Except(sidetone).Except(bands).Where(e => e != eqPreset).ToList();

        if (sidetone.Count > 0)
        {
            result.Add(Group("sidetone", "Hear my voice", "Hear yourself in the headset while you talk.",
                sidetone.Select(e => Row(e, deviceKind, bindings)).ToList()));
        }
        if (eqPreset is not null || bands.Count > 0)
        {
            var panel = new StackPanel();
            panel.Children.Add(new SectionHeader { Title = "Equalizer", Caption = "Make the sound warmer, brighter or clearer." });
            var group = new SettingsGroup();
            AutomationProperties.SetName(group, "Equalizer");
            if (eqPreset is not null)
            {
                group.Items.Add(Row(eqPreset, deviceKind, bindings, titleOverride: "Sound style"));
            }
            if (bands.Count > 0)
            {
                group.Items.Add(EqualizerBands(bands, deviceKind, bindings));
            }
            panel.Children.Add(group);
            result.Add(new BuiltSection("equalizer", "Equalizer", panel));
        }
        if (rest.Count > 0)
        {
            result.Add(Group("audio", "Sound", null, rest.Select(e => Row(e, deviceKind, bindings)).ToList()));
        }
        return result;
    }

    private static int BandNumber(string id) =>
        int.TryParse(id["audio.eq.band".Length..], NumberStyles.Integer, CultureInfo.InvariantCulture, out var n) ? n : 0;

    /// <summary>The equalizer: one named vertical slider per band (RangeValue for screen readers).</summary>
    private static FrameworkElement EqualizerBands(List<PropertyEntry> bands, string deviceKind, SectionBindings bindings)
    {
        var grid = new Grid { ColumnSpacing = 4, HorizontalAlignment = HorizontalAlignment.Stretch, Padding = new Thickness(16, 12, 16, 12) };
        for (var i = 0; i < bands.Count; i++)
        {
            grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star), MinWidth = 36 });
            var e = bands[i];
            var spec = e.Spec;
            var slider = new Slider
            {
                Orientation = Orientation.Vertical,
                Height = 140,
                Minimum = spec.Min ?? -12,
                Maximum = spec.Max ?? 12,
                StepFrequency = spec.Step ?? 1,
                SmallChange = spec.Step ?? 1,
                HorizontalAlignment = HorizontalAlignment.Center,
                IsEnabled = spec.IsWritable,
            };
            slider.ThumbToolTipValueConverter = new UnitFormatter(spec.Unit);
            AutomationProperties.SetName(slider, $"Equalizer band {spec.Label}");
            var updating = false;
            bindings.Track(e, () =>
            {
                updating = true;
                if (e.NumberValue is { } v)
                {
                    slider.Value = v;
                }
                updating = false;
            });
            slider.ValueChanged += (_, args) =>
            {
                if (!updating && spec.IsWritable)
                {
                    App.Properties.SetProperty(e.DeviceId, e.Id, args.NewValue);
                }
            };
            var label = new TextBlock { Text = spec.Label, Style = S(Res.TextStyle.Small), HorizontalAlignment = HorizontalAlignment.Center, TextWrapping = TextWrapping.Wrap, TextAlignment = TextAlignment.Center };
            AutomationProperties.SetAccessibilityView(label, AccessibilityView.Raw);
            var col = new StackPanel { Spacing = 6 };
            col.Children.Add(slider);
            col.Children.Add(label);
            Grid.SetColumn(col, i);
            grid.Children.Add(col);
        }
        var scroll = new ScrollViewer
        {
            Content = grid,
            HorizontalScrollMode = ScrollMode.Auto,
            HorizontalScrollBarVisibility = ScrollBarVisibility.Auto,
            VerticalScrollMode = ScrollMode.Disabled,
            VerticalScrollBarVisibility = ScrollBarVisibility.Disabled,
            IsTabStop = false,
        };
        var caption = bands.Any(b => b.Spec.Persistence == PropertyPersistence.Device) ? SavedOn(deviceKind) : null;
        var row = new SettingsRow { Header = "Bands", Description = caption ?? "Lower or raise each range of sounds.", ContentAlignment = CommunityToolkit.WinUI.Controls.ContentAlignment.Vertical };
        row.Content = scroll;
        return row;
    }

    private static IReadOnlyList<FrameworkElement> StatusRows(List<PropertyEntry> entries, string deviceKind, SectionBindings bindings)
    {
        var battery = entries.Where(e => e.Id.StartsWith("battery.", StringComparison.Ordinal)).ToList();
        var rows = new List<FrameworkElement>(BatteryRows(battery, deviceKind, bindings));
        rows.AddRange(entries.Except(battery).Select(e => Row(e, deviceKind, bindings)));
        return rows;
    }

    /// <summary>What a reading that can't be taken says: the last value with its age, else why there is none.</summary>
    private static string ReadingWords(PropertyEntry entry, string deviceKind) =>
        entry.Reading
        ?? (App.Properties.GetEntry(entry.DeviceId, PropertyIds.ConnectionLink)?.EnumValue == DeviceWording.LinkDown ? DeviceWording.OffWords(deviceKind)
            : entry.IsUnavailable ? "Not available right now" : "—");

    private static IReadOnlyList<FrameworkElement> BatteryRows(List<PropertyEntry> entries, string deviceKind, SectionBindings bindings)
    {
        var level = entries.FirstOrDefault(e => e.Id == PropertyIds.BatteryLevel);
        var charging = entries.FirstOrDefault(e => e.Id == PropertyIds.BatteryCharging);
        var rows = new List<FrameworkElement>();
        if (level is not null)
        {
            var text = new TextBlock { Style = S(Res.TextStyle.BodyStrong), VerticalAlignment = VerticalAlignment.Center };
            var pill = new StatusPill { Text = "Charging", Kind = StatusKind.Good, Visibility = Visibility.Collapsed, VerticalAlignment = VerticalAlignment.Center };
            var bar = new ProgressBar { Width = 120, Minimum = 0, Maximum = 100, VerticalAlignment = VerticalAlignment.Center };
            AutomationProperties.SetAccessibilityView(bar, AccessibilityView.Raw);
            var content = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 12 };
            content.Children.Add(bar);
            content.Children.Add(text);
            content.Children.Add(pill);
            var row = new SettingsRow { Header = "Battery", Glyph = Glyphs.Battery, Content = content };
            void Update()
            {
                var v = level.NumberValue;
                text.Text = ReadingWords(level, deviceKind);
                var shown = v ?? (level.LastValue is { ValueKind: System.Text.Json.JsonValueKind.Number } last ? last.GetDouble() : null);
                bar.Value = shown ?? 0;
                bar.Visibility = shown is null ? Visibility.Collapsed : Visibility.Visible;
                var isCharging = charging?.BoolValue == true;
                pill.Visibility = isCharging ? Visibility.Visible : Visibility.Collapsed;
                row.Description = v is < 15 && !isCharging ? "Low battery. Charge it soon."
                    : level.Reading is null && deviceKind == DeviceKinds.Mouse ? "The mouse reports this while it moves."
                    : null!;
                AutomationProperties.SetName(row, $"Battery {text.Text}{(isCharging ? ", charging" : "")}");
            }
            bindings.Track(level, Update);
            if (charging is not null)
            {
                bindings.Track(charging, Update);
            }
            rows.Add(row);
        }
        foreach (var e in entries.Where(e => e != level && !(e == charging && level is not null)))
        {
            rows.Add(Row(e, deviceKind, bindings));
        }
        return rows;
    }

    // ------------------------------------------------------------------ one row per property

    /// <summary>A row for one property: plain title, optional caption, and the control matching its descriptor.</summary>
    public static SettingsRow Row(PropertyEntry entry, string deviceKind, SectionBindings bindings, string? titleOverride = null)
    {
        var spec = entry.Spec;
        var (title, glyph, description) = Describe(spec, deviceKind);
        title = titleOverride ?? title;
        var saved = spec.IsWritable && spec.Persistence == PropertyPersistence.Device ? SavedOn(deviceKind) : null;
        var row = new SettingsRow { Header = title, Glyph = glyph };
        row.Tag = entry.Id;
        void SetDescription(string? live) =>
            row.Description = string.Join(" · ", new[] { live, description, saved, spec.Hint }.Where(s => !string.IsNullOrWhiteSpace(s)));

        if (!spec.IsWritable || spec.Type == PropertyType.Unknown)
        {
            var text = new TextBlock { Style = S(Res.TextStyle.BodyStrong), VerticalAlignment = VerticalAlignment.Center, IsTextSelectionEnabled = true };
            row.Content = text;
            bindings.Track(entry, () =>
            {
                text.Text = entry.Id == PropertyIds.ConnectionLink && entry.EnumValue == DeviceWording.LinkDown
                    ? DeviceWording.OffWords(deviceKind)
                    : ReadingWords(entry, deviceKind);
                AutomationProperties.SetName(text, $"{title}: {text.Text}");
            });
            SetDescription(null);
            return row;
        }

        switch (spec.Type)
        {
            case PropertyType.Bool:
            {
                var toggle = new ToggleSwitch { OnContent = "On", OffContent = "Off", MinWidth = 0 };
                var updating = false;
                bindings.Track(entry, () =>
                {
                    updating = true;
                    toggle.IsOn = entry.BoolValue == true;
                    updating = false;
                });
                toggle.Toggled += (_, _) =>
                {
                    if (!updating)
                    {
                        App.Properties.SetProperty(entry.DeviceId, entry.Id, toggle.IsOn);
                    }
                };
                row.Content = toggle;
                SetDescription(null);
                break;
            }
            case PropertyType.Number when spec.Min is { } min && spec.Max is { } max && max > min:
            {
                var step = spec.Step is > 0 ? spec.Step.Value : 1;
                var steps = (max - min) / step;
                if (steps <= 8)
                {
                    var values = Enumerable.Range(0, (int)Math.Round(steps) + 1).Select(i => min + i * step).ToList();
                    var seg = new SegmentedControl();
                    foreach (var v in values)
                    {
                        seg.Items.Add(PropertyEntry.FormatDisplay(spec, System.Text.Json.JsonSerializer.SerializeToElement(v)));
                    }
                    var updating = false;
                    bindings.Track(entry, () =>
                    {
                        updating = true;
                        seg.SelectedIndex = entry.NumberValue is { } cur ? values.FindIndex(v => Math.Abs(v - cur) < step / 2) : -1;
                        updating = false;
                    });
                    seg.SelectionChanged += (_, _) =>
                    {
                        if (!updating && seg.SelectedIndex >= 0)
                        {
                            App.Properties.SetProperty(entry.DeviceId, entry.Id, values[seg.SelectedIndex]);
                        }
                    };
                    row.Content = seg;
                    SetDescription(null);
                }
                else
                {
                    var slider = new Slider
                    {
                        Minimum = min,
                        Maximum = max,
                        StepFrequency = step,
                        SmallChange = step,
                        LargeChange = Math.Max(step, (max - min) / 10),
                        Width = 240,
                        TickFrequency = steps <= 20 ? step : 0,
                        TickPlacement = steps <= 20 ? TickPlacement.Outside : TickPlacement.None,
                        ThumbToolTipValueConverter = new UnitFormatter(spec.Unit),
                    };
                    var updating = false;
                    bindings.Track(entry, () =>
                    {
                        updating = true;
                        if (entry.NumberValue is { } v)
                        {
                            slider.Value = v;
                        }
                        updating = false;
                        SetDescription(entry.HasValue ? entry.DisplayValue : null);
                    });
                    slider.ValueChanged += (_, args) =>
                    {
                        if (!updating)
                        {
                            App.Properties.SetProperty(entry.DeviceId, entry.Id, args.NewValue);
                        }
                    };
                    row.Content = slider;
                }
                break;
            }
            case PropertyType.Enum when spec.Options.Count > 0:
            {
                var options = spec.Options;
                Selector picker;
                if (options.Count <= 4 && options.Sum(o => o.Label.Length) <= 40)
                {
                    var seg = new SegmentedControl();
                    foreach (var o in options)
                    {
                        seg.Items.Add(o.Label);
                    }
                    picker = seg;
                }
                else
                {
                    var combo = new ComboBox { MinWidth = 200 };
                    foreach (var o in options)
                    {
                        combo.Items.Add(o.Label);
                    }
                    picker = combo;
                }
                var updating = false;
                bindings.Track(entry, () =>
                {
                    updating = true;
                    picker.SelectedIndex = options.ToList().FindIndex(o => o.Value == entry.EnumValue);
                    updating = false;
                });
                picker.SelectionChanged += (_, _) =>
                {
                    if (!updating && picker.SelectedIndex >= 0)
                    {
                        // Options whose value is a number on the wire (e.g. polling rate "1000") are sent as numbers.
                        var raw = options[picker.SelectedIndex].Value;
                        object value = entry.Value is { ValueKind: System.Text.Json.JsonValueKind.Number }
                            && double.TryParse(raw, NumberStyles.Float, CultureInfo.InvariantCulture, out var n) ? n : raw;
                        App.Properties.SetProperty(entry.DeviceId, entry.Id, value);
                    }
                };
                row.Content = picker;
                SetDescription(null);
                break;
            }
            default:
            {
                var text = new TextBlock { Style = S(Res.TextStyle.BodyStrong) };
                bindings.Track(entry, () => text.Text = entry.DisplayValue);
                row.Content = text;
                SetDescription(null);
                break;
            }
        }
        return row;
    }

    /// <summary>Plain title, glyph and caption for a property id; the daemon's label for ids the app does not know.</summary>
    public static (string Title, string? Glyph, string? Description) Describe(PropertySpec spec, string deviceKind) => spec.Id switch
    {
        PropertyIds.PointerDpi => ("Pointer speed", "", null),
        PropertyIds.PointerPollingRateHz when deviceKind == DeviceKinds.Keyboard =>
            ("Polling rate", "\uE916", "How often the keyboard tells the PC which keys are down. Higher is faster."),
        PropertyIds.PointerPollingRateHz => ("Smoothness", "", "Smoother movement uses a little more battery."),
        PropertyIds.ConnectionType => ("Connected by", "", null),
        PropertyIds.ConnectionLink => ("Wireless link", null, null),
        PropertyIds.AudioSidetone => ("Hear my voice", "", null),
        PropertyIds.AudioSidetoneLevel => ("How loud", null, null),
        PropertyIds.MicGain => ("Microphone volume", "", null),
        PropertyIds.MicMute => ("Mute microphone", "", null),
        PropertyIds.MicMonitor => ("Hear my voice", null, "Play your microphone through the headset."),
        PropertyIds.PowerAutoOffMinutes => (deviceKind == DeviceKinds.Mouse ? "Go to sleep when not used" : "Turn off when not used", "", null),
        PropertyIds.BatteryCharging => ("Charging", Glyphs.Plug, null),
        _ when PropertyIds.IsButtonAction(spec.Id) => (spec.Label, null, null),
        _ => (string.IsNullOrWhiteSpace(spec.Label) ? spec.Id : spec.Label, GlyphFor(spec.Id), null),
    };

    /// <summary>The icon of a setting that keeps the service's own name, so its row lines up with the others.</summary>
    private static string? GlyphFor(string id) => id switch
    {
        PropertyIds.PointerSettingsSource => "\uE950", // chip
        "pointer.lift_off" => "\uE74A", // up
        "power.low_battery_percent" => Glyphs.Battery,
        _ when id.StartsWith("pointer.wheel", StringComparison.Ordinal) || id.StartsWith("pointer.thumb_wheel", StringComparison.Ordinal) => "\uE8CB", // up and down
        _ when id.StartsWith("pointer.", StringComparison.Ordinal) || id.StartsWith("buttons.", StringComparison.Ordinal) => "\uE962", // mouse
        _ when id.StartsWith("keys.", StringComparison.Ordinal) => "\uE765", // keyboard
        _ when id.StartsWith("lighting.", StringComparison.Ordinal) => "\uE706", // brightness
        _ => null,
    };

    private static string SavedOn(string deviceKind) => $"Saved on the {NavigationModel.KindNoun(deviceKind)}";

    /// <summary>Formats slider tooltips with the property's unit ("1600 DPI", "40%").</summary>
    private sealed partial class UnitFormatter(PropertyUnit? unit) : Microsoft.UI.Xaml.Data.IValueConverter
    {
        public object Convert(object value, Type targetType, object parameter, string language)
        {
            var v = value is double d ? d : 0;
            var spec = new PropertySpec { Unit = unit };
            return PropertyEntry.FormatDisplay(spec, System.Text.Json.JsonSerializer.SerializeToElement(v));
        }

        public object ConvertBack(object value, Type targetType, object parameter, string language) => throw new NotSupportedException();
    }
}
