// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Text.Json;
using Orlum.Client;

namespace Orlum.App.Services;

/// <summary>Top-level view state for a device page (design D5).</summary>
public enum DevicePageMode
{
    /// <summary>Device status is <c>ok</c> and at least one section has data to render.</summary>
    Controls,
    /// <summary>Device status is <c>ok</c>, but no lighting zones or properties exist for its page.</summary>
    CantControlYet,
    /// <summary>Device status is not <c>ok</c>; show the status and daemon hint instead of controls.</summary>
    StatusHint,
}

/// <summary>Data-driven section kinds rendered on device pages (design D4, D5, D6).</summary>
public enum DeviceSectionKind
{
    Lighting,
    Battery,
    Connection,
    [System.Diagnostics.CodeAnalysis.SuppressMessage("Naming", "CA1720", Justification = "Mirrors Orlum.Client.PropertyGroup.Pointer, whose name is the daemon's wire name.")]
    Pointer,
    Buttons,
    Audio,
    Microphone,
    Power,
    Sensors,
    Fans,
    /// <summary>What a keyboard's keys do, and how often it reports them.</summary>
    Keys,
    /// <summary>Lighting settings beside the colours: brightness and the backlight.</summary>
    Brightness,
    Other,
    /// <summary>The read-only battery, connection and pointer readings of a device without lighting.</summary>
    Status,
}

/// <summary>One concrete section on a device page together with the property specs it renders (empty for Lighting).</summary>
public sealed record DevicePageSection(
    DeviceSectionKind Kind,
    string Title,
    IReadOnlyList<PropertySpec> Properties);

/// <summary>Plain-language status or empty-state presentation for <see cref="DevicePageMode.StatusHint"/> and <see cref="DevicePageMode.CantControlYet"/>.</summary>
public sealed record DeviceStatusPresentation(
    string Title,
    string Message,
    string? Hint,
    bool ShowHelpLink,
    string? Badge = null);

/// <summary>Pure decision result describing what a device page should render (design D5).</summary>
public sealed record DevicePagePlan(
    DevicePageMode Mode,
    IReadOnlyList<DevicePageSection> Sections,
    DeviceStatusPresentation? EmptyOrStatusState,
    bool HasCoolingReadings);

/// <summary>
/// Pure section decision function (design D5, D6, D12): given a device's kind, status, zones, and
/// property descriptors/values, decides which sections a device page shows and when to display the
/// "can't control this device yet" state or the status/hint view.
/// </summary>
public static class DeviceSectionPlanner
{
    private static readonly DeviceSectionKind[] DefaultOrder =
    [
        DeviceSectionKind.Lighting,
        DeviceSectionKind.Brightness,
        DeviceSectionKind.Battery,
        DeviceSectionKind.Connection,
        DeviceSectionKind.Pointer,
        DeviceSectionKind.Keys,
        DeviceSectionKind.Buttons,
        DeviceSectionKind.Audio,
        DeviceSectionKind.Microphone,
        DeviceSectionKind.Power,
        DeviceSectionKind.Sensors,
        DeviceSectionKind.Fans,
        DeviceSectionKind.Other,
    ];

    private static readonly DeviceSectionKind[] MouseOrder =
    [
        DeviceSectionKind.Buttons,
        DeviceSectionKind.Pointer,
        DeviceSectionKind.Keys,
        DeviceSectionKind.Battery,
        DeviceSectionKind.Connection,
        DeviceSectionKind.Power,
        DeviceSectionKind.Lighting,
        DeviceSectionKind.Brightness,
        DeviceSectionKind.Audio,
        DeviceSectionKind.Microphone,
        DeviceSectionKind.Sensors,
        DeviceSectionKind.Fans,
        DeviceSectionKind.Other,
    ];

    private static readonly DeviceSectionKind[] HeadsetOrder =
    [
        DeviceSectionKind.Battery,
        DeviceSectionKind.Connection,
        DeviceSectionKind.Audio,
        DeviceSectionKind.Microphone,
        DeviceSectionKind.Power,
        DeviceSectionKind.Lighting,
        DeviceSectionKind.Brightness,
        DeviceSectionKind.Buttons,
        DeviceSectionKind.Pointer,
        DeviceSectionKind.Keys,
        DeviceSectionKind.Sensors,
        DeviceSectionKind.Fans,
        DeviceSectionKind.Other,
    ];

    private static readonly DeviceSectionKind[] MicrophoneOrder =
    [
        DeviceSectionKind.Microphone,
        DeviceSectionKind.Audio,
        DeviceSectionKind.Battery,
        DeviceSectionKind.Connection,
        DeviceSectionKind.Power,
        DeviceSectionKind.Lighting,
        DeviceSectionKind.Brightness,
        DeviceSectionKind.Buttons,
        DeviceSectionKind.Pointer,
        DeviceSectionKind.Keys,
        DeviceSectionKind.Sensors,
        DeviceSectionKind.Fans,
        DeviceSectionKind.Other,
    ];

    private static readonly DeviceSectionKind[] GpuOrder =
    [
        DeviceSectionKind.Sensors,
        DeviceSectionKind.Fans,
        DeviceSectionKind.Lighting,
        DeviceSectionKind.Brightness,
        DeviceSectionKind.Power,
        DeviceSectionKind.Battery,
        DeviceSectionKind.Connection,
        DeviceSectionKind.Pointer,
        DeviceSectionKind.Keys,
        DeviceSectionKind.Buttons,
        DeviceSectionKind.Audio,
        DeviceSectionKind.Microphone,
        DeviceSectionKind.Other,
    ];

    private static readonly DeviceSectionKind[] CoolingHostOrder =
    [
        DeviceSectionKind.Lighting,
        DeviceSectionKind.Brightness,
        DeviceSectionKind.Sensors,
        DeviceSectionKind.Fans,
        DeviceSectionKind.Power,
        DeviceSectionKind.Battery,
        DeviceSectionKind.Connection,
        DeviceSectionKind.Pointer,
        DeviceSectionKind.Keys,
        DeviceSectionKind.Buttons,
        DeviceSectionKind.Audio,
        DeviceSectionKind.Microphone,
        DeviceSectionKind.Other,
    ];

    private static readonly DeviceSectionKind[] SystemOrder =
    [
        DeviceSectionKind.Sensors,
        DeviceSectionKind.Fans,
        DeviceSectionKind.Power,
        DeviceSectionKind.Lighting,
        DeviceSectionKind.Brightness,
        DeviceSectionKind.Battery,
        DeviceSectionKind.Connection,
        DeviceSectionKind.Pointer,
        DeviceSectionKind.Keys,
        DeviceSectionKind.Buttons,
        DeviceSectionKind.Audio,
        DeviceSectionKind.Microphone,
        DeviceSectionKind.Other,
    ];

    /// <summary>Decide the sections and view mode for <paramref name="device"/>.</summary>
    public static DevicePagePlan Plan(
        DeviceSummary device,
        bool propertiesSupported = true,
        IReadOnlyDictionary<string, JsonElement>? propertyValues = null,
        IReadOnlySet<string>? unavailableProperties = null)
    {
        ArgumentNullException.ThrowIfNull(device);
        return Plan(
            device.Kind,
            device.Status,
            device.Hint,
            device.Zones,
            device.Properties,
            propertiesSupported,
            propertyValues,
            unavailableProperties,
            device.Id);
    }

    /// <summary>Pure overload accepting the individual device fields directly.</summary>
    public static DevicePagePlan Plan(
        string deviceKind,
        DeviceStatus status,
        string? hint,
        IReadOnlyList<ZoneSummary> zones,
        IReadOnlyList<PropertySpec> properties,
        bool propertiesSupported = true,
        IReadOnlyDictionary<string, JsonElement>? propertyValues = null,
        IReadOnlySet<string>? unavailableProperties = null,
        string deviceId = "")
    {
        if (status != DeviceStatus.Ok)
        {
            return new DevicePagePlan(
                DevicePageMode.StatusHint,
                [],
                StatusPresentation(status, hint, deviceKind, deviceId),
                HasCoolingReadings: false);
        }

        var hasLighting = zones is { Count: > 0 };
        var grouped = new Dictionary<DeviceSectionKind, List<PropertySpec>>();
        var readings = new List<PropertySpec>();
        if (propertiesSupported && properties is { Count: > 0 })
        {
            foreach (var spec in properties)
            {
                if (!ShouldIncludeProperty(spec, propertyValues, unavailableProperties))
                {
                    continue;
                }
                var sectionKind = GroupToSection(spec.Group, deviceKind);
                if (!hasLighting && !spec.IsWritable && IsStatusReading(spec.Group))
                {
                    readings.Add(spec);
                    continue;
                }
                if (!grouped.TryGetValue(sectionKind, out var list))
                {
                    list = [];
                    grouped[sectionKind] = list;
                }
                list.Add(spec);
            }
        }

        var order = OrderForKind(deviceKind);
        var sections = new List<DevicePageSection>();
        if (readings.Count > 0)
        {
            sections.Add(new DevicePageSection(DeviceSectionKind.Status, SectionTitle(DeviceSectionKind.Status), readings));
        }
        var hasCoolingReadings = false;

        foreach (var sectionKind in order)
        {
            if (sectionKind == DeviceSectionKind.Lighting)
            {
                if (hasLighting)
                {
                    sections.Add(new DevicePageSection(DeviceSectionKind.Lighting, SectionTitle(DeviceSectionKind.Lighting), []));
                }
                continue;
            }

            if (grouped.TryGetValue(sectionKind, out var props) && props.Count > 0)
            {
                sections.Add(new DevicePageSection(sectionKind, SectionTitle(sectionKind), props));
                if (sectionKind is DeviceSectionKind.Sensors or DeviceSectionKind.Fans)
                {
                    hasCoolingReadings = true;
                }
            }
        }

        if (sections.Count == 0)
        {
            return new DevicePagePlan(
                DevicePageMode.CantControlYet,
                [],
                new DeviceStatusPresentation(
                    Title: "Can't control this device yet",
                    Message: "Orlum can see this device but can't control it yet.",
                    Hint: null,
                    ShowHelpLink: true),
                HasCoolingReadings: false);
        }

        return new DevicePagePlan(
            DevicePageMode.Controls,
            sections,
            EmptyOrStatusState: null,
            HasCoolingReadings: hasCoolingReadings);
    }

    /// <summary>
    /// Map a wire <see cref="PropertyGroup"/> to its page section kind. A keyboard has no pointer: its polling rate
    /// is with its keys.
    /// </summary>
    public static DeviceSectionKind GroupToSection(PropertyGroup group, string deviceKind = "") => group switch
    {
        PropertyGroup.Pointer when deviceKind == DeviceKinds.Keyboard => DeviceSectionKind.Keys,
        PropertyGroup.Battery => DeviceSectionKind.Battery,
        PropertyGroup.Connection => DeviceSectionKind.Connection,
        PropertyGroup.Pointer => DeviceSectionKind.Pointer,
        PropertyGroup.Buttons => DeviceSectionKind.Buttons,
        PropertyGroup.Audio => DeviceSectionKind.Audio,
        PropertyGroup.Microphone => DeviceSectionKind.Microphone,
        PropertyGroup.Power => DeviceSectionKind.Power,
        PropertyGroup.Sensors => DeviceSectionKind.Sensors,
        PropertyGroup.Fans => DeviceSectionKind.Fans,
        PropertyGroup.Keys => DeviceSectionKind.Keys,
        PropertyGroup.Lighting => DeviceSectionKind.Brightness,
        _ => DeviceSectionKind.Other,
    };

    /// <summary>Plain-language title for a section kind.</summary>
    public static string SectionTitle(DeviceSectionKind kind) => kind switch
    {
        DeviceSectionKind.Lighting => "Lighting",
        DeviceSectionKind.Battery => "Battery",
        DeviceSectionKind.Connection => "Connection",
        DeviceSectionKind.Pointer => "Pointer",
        DeviceSectionKind.Buttons => "Buttons",
        DeviceSectionKind.Audio => "Audio",
        DeviceSectionKind.Microphone => "Microphone",
        DeviceSectionKind.Power => "Power",
        DeviceSectionKind.Sensors => "Sensors",
        DeviceSectionKind.Fans => "Fans",
        DeviceSectionKind.Keys => "Keys",
        DeviceSectionKind.Brightness => "Brightness",
        DeviceSectionKind.Other => "Other settings",
        DeviceSectionKind.Status => "Status",
        _ => "Other settings",
    };

    /// <summary>Build the plain-language status and hint presentation for a non-<see cref="DeviceStatus.Ok"/> device.</summary>
    public static DeviceStatusPresentation StatusPresentation(DeviceStatus status, string? hint, string kind = "", string deviceId = "")
    {
        if (DeviceWording.IsAsleep(status, kind, deviceId))
        {
            var noun = NavigationModel.KindNoun(kind);
            var badge = DeviceWording.AsleepWords(kind);
            var (title, message) = kind switch
            {
                DeviceKinds.Keyboard => ("Asleep", "The keyboard is asleep. Press a key to wake it."),
                DeviceKinds.Mouse => ("Asleep", "The mouse is asleep. Move it to wake it."),
                _ => (badge, $"The receiver is connected. Turn the {noun} on to use it."),
            };
            return new(title, message, null, ShowHelpLink: false, badge);
        }
        return StatusByWord(status, hint, NavigationModel.KindNoun(kind is { Length: > 0 } ? kind : DeviceKinds.Other));
    }

    /// <summary>
    /// What is wrong and what to do, in plain words. The service's own reason stays in <see cref="DeviceStatusPresentation.Hint"/>
    /// for the page's Details.
    /// </summary>
    private static DeviceStatusPresentation StatusByWord(DeviceStatus status, string? hint, string noun) => status switch
    {
        DeviceStatus.Offline => new(
            "Offline",
            $"This {noun} isn't connected right now. Plug it in or turn it on, and this page comes back by itself.",
            hint,
            ShowHelpLink: false),
        DeviceStatus.Busy => new(
            "In use by another app",
            $"Another app is controlling this {noun}, often the maker's own lighting app. Close that app and Orlum takes over again.",
            hint,
            ShowHelpLink: true),
        DeviceStatus.AccessDenied => new(
            "Permission needed",
            $"Windows didn't let Orlum open this {noun}. Restarting your PC usually fixes this.",
            hint,
            ShowHelpLink: true),
        DeviceStatus.Unsupported => new(
            "Not supported yet",
            $"Orlum can see this {noun} but can't control it yet.",
            hint,
            ShowHelpLink: true),
        _ => new(
            "Not responding",
            $"This {noun} stopped answering Orlum. Unplug it and plug it back in. If that doesn't help, restart your PC.",
            hint,
            ShowHelpLink: true),
    };

    private static bool ShouldIncludeProperty(
        PropertySpec spec,
        IReadOnlyDictionary<string, JsonElement>? values,
        IReadOnlySet<string>? unavailable)
    {
        // Writable properties always render from their descriptors.
        if (spec.IsWritable)
        {
            return true;
        }
        // Sensor and fan readings are omitted when reported unavailable with no value. Battery, link and polling
        // rate are always shown: a wireless device that is idle still has them, with the last value or in words.
        if (unavailable is not null && unavailable.Contains(spec.Id) && !IsStatusReading(spec.Group))
        {
            return values is not null && values.ContainsKey(spec.Id);
        }
        return true;
    }

    private static bool IsStatusReading(PropertyGroup group) =>
        group is PropertyGroup.Battery or PropertyGroup.Connection or PropertyGroup.Pointer;

    private static DeviceSectionKind[] OrderForKind(string deviceKind) => deviceKind switch
    {
        DeviceKinds.Mouse => MouseOrder,
        DeviceKinds.Headset => HeadsetOrder,
        DeviceKinds.Microphone => MicrophoneOrder,
        DeviceKinds.Gpu => GpuOrder,
        DeviceKinds.Motherboard or DeviceKinds.Cooler or DeviceKinds.FanHub => CoolingHostOrder,
        DeviceKinds.System => SystemOrder,
        _ => DefaultOrder,
    };
}
