// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//
// DTOs mirroring crates/lightsmith-proto/src/types.rs and the lightsmith-core types they embed.
// Property names map to snake_case through LightsmithJson.Options; unknown members are ignored.
using System.Text.Json;

namespace Lightsmith.Client;

// ---------------------------------------------------------------- enums

/// <summary><c>DeviceStatus</c>: ok | offline | busy | access_denied | unsupported | error (unknown → Error).</summary>
public enum DeviceStatus { Ok, Offline, Busy, AccessDenied, Unsupported, Error }

/// <summary>Per-device mutation outcome (unknown → Failed).</summary>
public enum Outcome { Applied, Deferred, Skipped, Absent, Failed }

/// <summary><c>profile.changed</c> action (unknown → Unknown).</summary>
public enum ProfileAction { Loaded, Saved, Deleted, Unknown }

/// <summary>Client kinds for <c>daemon.hello</c> / <c>daemon.status</c> (strings on the wire).</summary>
public static class ClientKinds
{
    public const string Ui = "ui";
    public const string Cli = "cli";
    public const string Mcp = "mcp";
    public const string Other = "other";
}

/// <summary>Device kinds (strings on the wire; new kinds may appear).</summary>
public static class DeviceKinds
{
    public const string Motherboard = "motherboard";
    public const string Dram = "dram";
    public const string Gpu = "gpu";
    public const string Keyboard = "keyboard";
    public const string Mouse = "mouse";
    public const string Mousepad = "mousepad";
    public const string Headset = "headset";
    public const string Cooler = "cooler";
    public const string FanHub = "fan_hub";
    public const string LedStrip = "led_strip";
    public const string Light = "light";
    public const string Speaker = "speaker";
    public const string Other = "other";

    public static readonly IReadOnlyList<string> All =
        [Motherboard, Dram, Gpu, Keyboard, Mouse, Mousepad, Headset, Cooler, FanHub, LedStrip, Light, Speaker, Other];
}

/// <summary>Event names for <c>events.subscribe</c>.</summary>
public static class EventNames
{
    public const string DeviceAdded = "device.added";
    public const string DeviceChanged = "device.changed";
    public const string DeviceRemoved = "device.removed";
    public const string DeviceError = "device.error";
    public const string StateChanged = "state.changed";
    public const string ProfileChanged = "profile.changed";
}

// ---------------------------------------------------------------- daemon.hello

public sealed record HelloClient(string Name, string Kind);

public sealed record HelloParams(int Protocol, HelloClient Client);

public sealed record HelloResult
{
    public int Protocol { get; init; }
    public string DaemonVersion { get; init; } = "";
    public IReadOnlyList<string> Capabilities { get; init; } = [];
}

// ---------------------------------------------------------------- devices

/// <summary>Inclusive range, serialized by serde as <c>{"start":a,"end":b}</c>.</summary>
public sealed record UIntRange
{
    public uint Start { get; init; }
    public uint End { get; init; }
}

/// <summary>Inclusive resize bounds for a linear zone.</summary>
public sealed record ResizableRange
{
    public int Min { get; init; }
    public int Max { get; init; }
}

public sealed record ZoneSummary
{
    public string Name { get; init; } = "";
    /// <summary>single | linear | matrix.</summary>
    public string Shape { get; init; } = "";
    public int LedCount { get; init; }
    public ResizableRange? Resizable { get; init; }
}

public sealed record Caps
{
    public bool Direct { get; init; }
    public bool PerLed { get; init; }
    public bool HardwareBrightness { get; init; }
    public bool ResizableZones { get; init; }
    public bool SaveToFlash { get; init; }
    public bool HardwareModes { get; init; }
    /// <summary>rgb | rgbw.</summary>
    public string OutputFormat { get; init; } = "rgb";
}

/// <summary>Summary of a device (<c>devices.list</c>, <c>device.added</c>, <c>device.changed</c>).</summary>
public record DeviceSummary
{
    public string Id { get; init; } = "";
    /// <summary>See <see cref="DeviceKinds"/>.</summary>
    public string Kind { get; init; } = "";
    public string Vendor { get; init; } = "";
    public string Name { get; init; } = "";
    public string Location { get; init; } = "";
    public string? Serial { get; init; }
    public DeviceStatus Status { get; init; }
    public string? Hint { get; init; }
    public IReadOnlyList<ZoneSummary> Zones { get; init; } = [];
    /// <summary>Hardware mode names; parameters are in <see cref="DeviceDetail.ModeParams"/>.</summary>
    public IReadOnlyList<string> Modes { get; init; } = [];
    public Caps Caps { get; init; } = new();
    public ulong MinFrameIntervalMs { get; init; }
    public ulong? KeepaliveIntervalMs { get; init; }
}

/// <summary>Hardware mode parameter ranges (<c>ModeParams</c>).</summary>
public sealed record ModeParams
{
    public UIntRange? Speed { get; init; }
    public UIntRange? Brightness { get; init; }
    /// <summary>Allowed number of colours (min..=max).</summary>
    public UIntRange Colors { get; init; } = new();
    /// <summary>Allowed directions (snake_case: left, right, up, down, horizontal, vertical, clockwise, counter_clockwise, inward, outward).</summary>
    public IReadOnlyList<string> Directions { get; init; } = [];
}

public sealed record ModeInfo
{
    public string Name { get; init; } = "";
    public ModeParams Params { get; init; } = new();
}

/// <summary>Hardware mode settings (<c>ModeSettings</c>), sent with <c>state.set_mode</c>. Nulls are omitted.</summary>
public sealed record ModeSettings
{
    public uint? Speed { get; init; }
    public uint? Brightness { get; init; }
    /// <summary><c>#rrggbb</c> colours.</summary>
    public IReadOnlyList<string>? Colors { get; init; }
    public string? Direction { get; init; }
}

public sealed record LedPos
{
    public float X { get; init; }
    public float Y { get; init; }
}

public sealed record Led
{
    public string Name { get; init; } = "";
    public LedPos LocalPos { get; init; } = new();
}

public sealed record ZoneLeds
{
    public string Zone { get; init; } = "";
    public IReadOnlyList<Led> Leds { get; init; } = [];
}

/// <summary>Full device details (<c>devices.get</c>): the summary fields plus mode parameters and LEDs.</summary>
public sealed record DeviceDetail : DeviceSummary
{
    public IReadOnlyList<ModeInfo> ModeParams { get; init; } = [];
    public IReadOnlyList<ZoneLeds> ZoneLeds { get; init; } = [];
}

public sealed record DevicesListResult
{
    public IReadOnlyList<DeviceSummary> Devices { get; init; } = [];
}

public sealed record DevicesGetResult
{
    public DeviceDetail Device { get; init; } = new();
}

public sealed record DevicesRescanResult
{
    public IReadOnlyList<string> Added { get; init; } = [];
    public IReadOnlyList<string> Removed { get; init; } = [];
    public IReadOnlyList<string> Opening { get; init; } = [];
}

// ---------------------------------------------------------------- daemon.status

public sealed record DeviceCounts
{
    public uint Total { get; init; }
    public IReadOnlyDictionary<string, uint> ByStatus { get; init; } = new Dictionary<string, uint>();
}

public sealed record ConnectedClient
{
    public string Name { get; init; } = "";
    /// <summary>See <see cref="ClientKinds"/>.</summary>
    public string Kind { get; init; } = "";
    public string ConnectedAt { get; init; } = "";
}

/// <summary>Who last changed a device, e.g. client <c>mcp:Claude</c>, method <c>state.set_color</c>.</summary>
public sealed record LastChange
{
    public string DeviceId { get; init; } = "";
    public string Client { get; init; } = "";
    public string Method { get; init; } = "";
    public string At { get; init; } = "";
}

public sealed record DaemonWarning
{
    public string Code { get; init; } = "";
    public string Message { get; init; } = "";
    public string? Hint { get; init; }
}

public sealed record StatusResult
{
    public string DaemonVersion { get; init; } = "";
    public int Protocol { get; init; }
    public uint Pid { get; init; }
    /// <summary>e.g. <c>service</c> or <c>run</c>.</summary>
    public string Mode { get; init; } = "";
    public string StartedAt { get; init; } = "";
    public ulong UptimeS { get; init; }
    public string? Instance { get; init; }
    public string DataDir { get; init; } = "";
    public string LogDir { get; init; } = "";
    public string Scan { get; init; } = "";
    public DeviceCounts Devices { get; init; } = new();
    public IReadOnlyList<ConnectedClient> Clients { get; init; } = [];
    public IReadOnlyList<LastChange> LastChanges { get; init; } = [];
    public IReadOnlyList<DaemonWarning> Warnings { get; init; } = [];
}

// ---------------------------------------------------------------- state

/// <summary>Per-device desired state entry (<c>state.get</c>). <see cref="Source"/> is null when unmanaged.</summary>
public sealed record DeviceState
{
    public string Id { get; init; } = "";
    public Source? Source { get; init; }
    /// <summary>0.0–1.0.</summary>
    public float Brightness { get; init; } = 1f;
    public DeviceStatus Status { get; init; }
}

public sealed record StateGetResult
{
    public IReadOnlyList<DeviceState> Devices { get; init; } = [];
    public string? ActiveProfile { get; init; }
}

public sealed record DeviceOutcome
{
    public string Id { get; init; } = "";
    public Outcome Outcome { get; init; }
    /// <summary>Error code for failed/skipped outcomes (see <see cref="ErrorCodes"/>).</summary>
    public string? Code { get; init; }
    public string? Message { get; init; }
}

/// <summary>Result of every <c>state.*</c> mutation and <c>profiles.load</c>.</summary>
public sealed record MutationResult
{
    public IReadOnlyList<DeviceOutcome> Devices { get; init; } = [];

    /// <summary>True when at least one device was applied or deferred (the CLI's exit-0 rule).</summary>
    public bool AnySucceeded => Devices.Any(d => d.Outcome is Outcome.Applied or Outcome.Deferred);

    /// <summary>Devices whose outcome is <see cref="Outcome.Failed"/>.</summary>
    public IEnumerable<DeviceOutcome> Failures => Devices.Where(d => d.Outcome == Outcome.Failed);
}

// ---------------------------------------------------------------- effects

/// <summary>
/// Parameter description (<c>ParamSpec</c>). <see cref="Type"/> is one of color | color_list | number | enum | bool;
/// the kind-specific fields are null for other types. <see cref="Default"/> is the raw ParamValue: bool, number,
/// <c>"#rrggbb"</c>, an array of colours, or an enum string.
/// </summary>
public sealed record ParamSpec
{
    public string Key { get; init; } = "";
    public string Label { get; init; } = "";
    public string? Description { get; init; }
    public JsonElement Default { get; init; }
    public string Type { get; init; } = "";
    // color_list
    public int? MinLen { get; init; }
    public int? MaxLen { get; init; }
    // number
    public double? Min { get; init; }
    public double? Max { get; init; }
    public double? Step { get; init; }
    public string? Unit { get; init; }
    // enum
    public IReadOnlyList<string>? Options { get; init; }
}

/// <summary>Known <see cref="ParamSpec.Type"/> values.</summary>
public static class ParamTypes
{
    public const string Color = "color";
    public const string ColorList = "color_list";
    public const string Number = "number";
    public const string Enum = "enum";
    public const string Bool = "bool";
}

public sealed record EffectInfo
{
    /// <summary>kebab-case id, e.g. <c>rainbow-wave</c>.</summary>
    public string Id { get; init; } = "";
    public string Name { get; init; } = "";
    public string Description { get; init; } = "";
    public bool Animated { get; init; }
    public IReadOnlyList<ParamSpec> Params { get; init; } = [];
}

public sealed record EffectsListResult
{
    public IReadOnlyList<EffectInfo> Effects { get; init; } = [];
}

// ---------------------------------------------------------------- profiles

public sealed record ProfileSummary
{
    public string Name { get; init; } = "";
    public string Modified { get; init; } = "";
    public int? DeviceCount { get; init; }
    public bool? Valid { get; init; }
    public string? Error { get; init; }
}

public sealed record ProfilesListResult
{
    public IReadOnlyList<ProfileSummary> Profiles { get; init; } = [];
}

public sealed record ProfilesSaveResult
{
    public string Name { get; init; } = "";
    public bool Overwritten { get; init; }
}

// ---------------------------------------------------------------- events.subscribe

public sealed record SubscribeResult
{
    public IReadOnlyList<string> Subscribed { get; init; } = [];
}

// ---------------------------------------------------------------- diagnostics.conflicts

public sealed record ConflictEntry
{
    public string Kind { get; init; } = "";
    public string Name { get; init; } = "";
    public string Detail { get; init; } = "";
}

public sealed record SoftwareConflict
{
    public string Id { get; init; } = "";
    public string Name { get; init; } = "";
    public IReadOnlyList<string> Processes { get; init; } = [];
    public IReadOnlyList<string> Services { get; init; } = [];
    public IReadOnlyList<string> AffectedDevices { get; init; } = [];
    public string? Hint { get; init; }
}

public sealed record DynamicLightingConflict
{
    public string State { get; init; } = "";
    public IReadOnlyList<string> AffectedDevices { get; init; } = [];
    public string? Hint { get; init; }
}

public sealed record ConflictsResult
{
    public IReadOnlyList<ConflictEntry> Conflicts { get; init; } = [];
    public string? CheckedAt { get; init; }
    public IReadOnlyList<SoftwareConflict>? Software { get; init; }
    public DynamicLightingConflict? DynamicLighting { get; init; }
    public string? Hint { get; init; }
}

// ---------------------------------------------------------------- notifications

/// <summary>Base type of server notifications. Unknown notification methods are dropped by the client.</summary>
public abstract record LightsmithNotification(string Method);

public sealed record DeviceAddedNotification(DeviceSummary Device) : LightsmithNotification(EventNames.DeviceAdded);

public sealed record DeviceChangedNotification(DeviceSummary Device) : LightsmithNotification(EventNames.DeviceChanged);

public sealed record DeviceRemovedNotification(string Id) : LightsmithNotification(EventNames.DeviceRemoved);

public sealed record DeviceErrorNotification(string Id, string Code, string Message) : LightsmithNotification(EventNames.DeviceError);

/// <summary><c>state.changed</c>: a device's desired source (null = unmanaged) and brightness changed.</summary>
public sealed record StateChangedNotification(string Id, Source? Source, float Brightness) : LightsmithNotification(EventNames.StateChanged);

public sealed record ProfileChangedNotification(string Name, ProfileAction Action) : LightsmithNotification(EventNames.ProfileChanged);
