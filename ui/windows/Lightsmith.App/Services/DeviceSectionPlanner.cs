// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using System.Text.Json;
using Lightsmith.Client;

namespace Lightsmith.App.Services;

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
    Pointer,
    Buttons,
    Audio,
    Microphone,
    Power,
    Sensors,
    Fans,
    Other,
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
    bool ShowHelpLink);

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
        DeviceSectionKind.Battery,
        DeviceSectionKind.Connection,
        DeviceSectionKind.Pointer,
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
        DeviceSectionKind.Battery,
        DeviceSectionKind.Connection,
        DeviceSectionKind.Power,
        DeviceSectionKind.Lighting,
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
        DeviceSectionKind.Buttons,
        DeviceSectionKind.Pointer,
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
        DeviceSectionKind.Buttons,
        DeviceSectionKind.Pointer,
        DeviceSectionKind.Sensors,
        DeviceSectionKind.Fans,
        DeviceSectionKind.Other,
    ];

    private static readonly DeviceSectionKind[] GpuOrder =
    [
        DeviceSectionKind.Sensors,
        DeviceSectionKind.Fans,
        DeviceSectionKind.Lighting,
        DeviceSectionKind.Power,
        DeviceSectionKind.Battery,
        DeviceSectionKind.Connection,
        DeviceSectionKind.Pointer,
        DeviceSectionKind.Buttons,
        DeviceSectionKind.Audio,
        DeviceSectionKind.Microphone,
        DeviceSectionKind.Other,
    ];

    private static readonly DeviceSectionKind[] CoolingHostOrder =
    [
        DeviceSectionKind.Lighting,
        DeviceSectionKind.Sensors,
        DeviceSectionKind.Fans,
        DeviceSectionKind.Power,
        DeviceSectionKind.Battery,
        DeviceSectionKind.Connection,
        DeviceSectionKind.Pointer,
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
        DeviceSectionKind.Battery,
        DeviceSectionKind.Connection,
        DeviceSectionKind.Pointer,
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
            unavailableProperties);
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
        IReadOnlySet<string>? unavailableProperties = null)
    {
        if (status != DeviceStatus.Ok)
        {
            return new DevicePagePlan(
                DevicePageMode.StatusHint,
                [],
                StatusPresentation(status, hint),
                HasCoolingReadings: false);
        }

        var grouped = new Dictionary<DeviceSectionKind, List<PropertySpec>>();
        if (propertiesSupported && properties is { Count: > 0 })
        {
            foreach (var spec in properties)
            {
                if (!ShouldIncludeProperty(spec, propertyValues, unavailableProperties))
                {
                    continue;
                }
                var sectionKind = GroupToSection(spec.Group);
                if (!grouped.TryGetValue(sectionKind, out var list))
                {
                    list = [];
                    grouped[sectionKind] = list;
                }
                list.Add(spec);
            }
        }

        var hasLighting = zones is { Count: > 0 };
        var order = OrderForKind(deviceKind);
        var sections = new List<DevicePageSection>();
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
                    Message: "Lightsmith can see this device but can't control it yet.",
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

    /// <summary>Map a wire <see cref="PropertyGroup"/> to its page section kind.</summary>
    public static DeviceSectionKind GroupToSection(PropertyGroup group) => group switch
    {
        PropertyGroup.Battery => DeviceSectionKind.Battery,
        PropertyGroup.Connection => DeviceSectionKind.Connection,
        PropertyGroup.Pointer => DeviceSectionKind.Pointer,
        PropertyGroup.Buttons => DeviceSectionKind.Buttons,
        PropertyGroup.Audio => DeviceSectionKind.Audio,
        PropertyGroup.Microphone => DeviceSectionKind.Microphone,
        PropertyGroup.Power => DeviceSectionKind.Power,
        PropertyGroup.Sensors => DeviceSectionKind.Sensors,
        PropertyGroup.Fans => DeviceSectionKind.Fans,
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
        DeviceSectionKind.Other => "Other settings",
        _ => "Other settings",
    };

    /// <summary>Build the plain-language status and hint presentation for a non-<see cref="DeviceStatus.Ok"/> device.</summary>
    public static DeviceStatusPresentation StatusPresentation(DeviceStatus status, string? hint) => status switch
    {
        DeviceStatus.Offline => new(
            "Offline",
            "This device isn't connected right now.",
            hint,
            ShowHelpLink: false),
        DeviceStatus.Busy => new(
            "In use by another app",
            "Another app is controlling this device. Close it to use Lightsmith.",
            hint,
            ShowHelpLink: true),
        DeviceStatus.AccessDenied => new(
            "Permission needed",
            "Lightsmith couldn't open this device.",
            hint,
            ShowHelpLink: true),
        DeviceStatus.Unsupported => new(
            "Not supported yet",
            "Lightsmith can see this device but doesn't support it yet.",
            hint,
            ShowHelpLink: true),
        _ => new(
            "Couldn't reach this device",
            "Something went wrong talking to this device.",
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
        // Read-only readings are omitted only when explicitly reported unavailable and no value exists.
        if (unavailable is not null && unavailable.Contains(spec.Id))
        {
            return values is not null && values.ContainsKey(spec.Id);
        }
        return true;
    }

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
