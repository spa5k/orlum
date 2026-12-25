// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//
// DTOs mirroring crates/orlum-proto/src/types.rs and the orlum-core types they embed.
// Property names map to snake_case through OrlumJson.Options; unknown members are ignored.
using System.Diagnostics.CodeAnalysis;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace Orlum.Client;

// ---------------------------------------------------------------- enums

/// <summary><c>DeviceStatus</c>: ok | offline | busy | access_denied | unsupported | error (unknown → Error).</summary>
public enum DeviceStatus { Ok, Offline, Busy, AccessDenied, Unsupported, Error }

/// <summary>Per-device mutation outcome (unknown → Failed).</summary>
public enum Outcome { Applied, Deferred, Skipped, Absent, Failed }

/// <summary><c>profile.changed</c> action (unknown → Unknown).</summary>
public enum ProfileAction { Loaded, Saved, Deleted, Updated, Unknown }

/// <summary>Whether a device property can be changed (<c>read</c> | <c>read_write</c>).</summary>
public enum PropertyAccess { Read, ReadWrite }

/// <summary>Where a written property value lives (<c>device</c> | <c>daemon</c> | <c>none</c>).</summary>
public enum PropertyPersistence { Device, Daemon, None }

/// <summary>Value type of a device property (<c>bool</c> | <c>number</c> | <c>enum</c>; unknown → Unknown).</summary>
public enum PropertyType { Bool, Number, Enum, Unknown }

/// <summary>Capability group a device property belongs to (unknown → Unknown).</summary>
public enum PropertyGroup
{
    Battery,
    Connection,
    [SuppressMessage("Naming", "CA1720", Justification = "The wire name 'pointer' is derived from this member name by TolerantEnumConverter; renaming breaks the daemon contract.")]
    Pointer,
    Buttons,
    Audio,
    Microphone,
    Power,
    Fans,
    Sensors,
    /// <summary>What a keyboard's keys do (media keys first, turn off Caps Lock).</summary>
    Keys,
    /// <summary>Lighting settings the device has beside its colours (brightness, backlight mode).</summary>
    Lighting,
    Unknown,
}

/// <summary>Unit of a <c>number</c> property (unknown → Unknown).</summary>
public enum PropertyUnit
{
    Percent,
    Celsius,
    Rpm,
    Hz,
    Dpi,
    Db,
    Minutes,
    Unknown,
}

/// <summary>Capability names advertised in <c>daemon.hello</c>.</summary>
public static class Capabilities
{
    public const string Devices = "devices";
    public const string StateStatic = "state.static";
    public const string StateMode = "state.mode";
    public const string StateOff = "state.off";
    public const string StateEffect = "state.effect";
    public const string Effects = "effects";
    public const string Profiles = "profiles";
    public const string Events = "events";
    public const string DiagnosticsConflicts = "diagnostics.conflicts";
    /// <summary><c>devices.resize_zone</c> is available.</summary>
    public const string ZoneResize = "zone_resize";
    /// <summary>Profile metadata (<c>profiles.set_meta</c>, <c>display_name</c>/<c>icon</c>/<c>order</c>/<c>preview</c>) is available.</summary>
    public const string ProfileMeta = "scene_meta";
    /// <summary><c>profiles.ready_made</c> and <c>profiles.add</c> are available.</summary>
    public const string ReadyMadeProfiles = "ready_made_profiles";
    /// <summary><c>properties.get</c>/<c>properties.set</c>, <c>property.changed</c> and <c>DeviceSummary.properties</c> are available.</summary>
    public const string Properties = "properties";
    /// <summary><c>packs.list</c>, <c>packs.try</c>, <c>packs.keep</c> and <c>packs.remove</c> are available.</summary>
    public const string Packs = "packs";
}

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
    public const string Microphone = "microphone";
    public const string System = "system";
    public const string Other = "other";

    public static readonly IReadOnlyList<string> All =
        [Motherboard, Dram, Gpu, Keyboard, Mouse, Mousepad, Headset, Cooler, FanHub, LedStrip, Light, Speaker, Microphone, System, Other];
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
    public const string PropertyChanged = "property.changed";

    /// <summary>All events except <see cref="PropertyChanged"/> (does not trigger volatile sensor polling).</summary>
    public static readonly IReadOnlyList<string> BaseEvents =
        [DeviceAdded, DeviceChanged, DeviceRemoved, DeviceError, StateChanged, ProfileChanged];

    /// <summary>All contract events including <see cref="PropertyChanged"/> (enables volatile polling while subscribed).</summary>
    public static readonly IReadOnlyList<string> AllEvents =
        [DeviceAdded, DeviceChanged, DeviceRemoved, DeviceError, StateChanged, ProfileChanged, PropertyChanged];
}

/// <summary>Profile icon ids accepted in <c>[meta] icon</c> and <c>profiles.set_meta</c>.</summary>
public static class ProfileIcons
{
    public const string Standard = "scene";
    public const string Power = "power";
    public const string Work = "work";
    public const string Moon = "moon";
    public const string Sun = "sun";
    public const string Game = "game";
    public const string Film = "film";
    public const string Music = "music";
    public const string Focus = "focus";
    public const string Party = "party";
    public const string Sleep = "sleep";
    public const string Heart = "heart";
    public const string Fire = "fire";
    public const string Water = "water";
    public const string Star = "star";
    public const string Leaf = "leaf";
    public const string Cloud = "cloud";

    public static readonly IReadOnlyList<string> All =
        [Standard, Power, Work, Moon, Sun, Star, Cloud, Water, Fire, Leaf, Game, Film, Music, Focus, Party, Sleep, Heart];
}

/// <summary>Well-known device property ids (<c>openspec/config.yaml</c>).</summary>
public static class PropertyIds
{
    public const string BatteryLevel = "battery.level";
    public const string BatteryCharging = "battery.charging";
    public const string ConnectionType = "connection.type";
    public const string ConnectionLink = "connection.link";
    public const string PointerDpi = "pointer.dpi";
    public const string PointerPollingRateHz = "pointer.polling_rate_hz";
    public const string PointerSettingsSource = "pointer.settings_source";
    public const string AudioSidetone = "audio.sidetone";
    public const string AudioSidetoneLevel = "audio.sidetone_level";
    public const string AudioEqPreset = "audio.eq_preset";
    public const string MicGain = "mic.gain";
    public const string MicMute = "mic.mute";
    public const string MicMonitor = "mic.monitor";
    public const string PowerAutoOffMinutes = "power.auto_off_minutes";

    public static string ButtonAction(int n) => $"buttons.{n}.action";
    public static string EqBand(int n) => $"audio.eq.band{n}";
    public static string FanRpm(int n) => $"fan.{n}.rpm";
    public static string FanDuty(int n) => $"fan.{n}.duty";
    public static string Temp(string name) => $"temp.{name}";
    public static string Load(string name) => $"load.{name}";

    /// <summary>True for a <c>buttons.&lt;n&gt;.action</c> id.</summary>
    public static bool IsButtonAction(string id)
    {
        if (!id.StartsWith("buttons.", StringComparison.Ordinal) || !id.EndsWith(".action", StringComparison.Ordinal))
        {
            return false;
        }
        var middle = id.AsSpan("buttons.".Length, id.Length - "buttons.".Length - ".action".Length);
        if (middle.IsEmpty)
        {
            return false;
        }
        foreach (var c in middle)
        {
            if (c is < '0' or > '9')
            {
                return false;
            }
        }
        return true;
    }
}

/// <summary>Display helpers for <see cref="PropertyUnit"/>.</summary>
public static class PropertyUnitUtil
{
    /// <summary>Short display suffix (<c>%</c>, <c>°C</c>, <c>rpm</c>, ...).</summary>
    public static string Suffix(PropertyUnit? unit) => unit switch
    {
        PropertyUnit.Percent => "%",
        PropertyUnit.Celsius => "°C",
        PropertyUnit.Rpm => "rpm",
        PropertyUnit.Hz => "Hz",
        PropertyUnit.Dpi => "dpi",
        PropertyUnit.Db => "dB",
        PropertyUnit.Minutes => "min",
        _ => "",
    };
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

/// <summary>One allowed value of an <c>enum</c> device property.</summary>
public sealed record PropertyOption
{
    /// <summary>Stable snake_case value.</summary>
    public string Value { get; init; } = "";
    /// <summary>Plain-English display label.</summary>
    public string Label { get; init; } = "";
}

/// <summary>Self-describing descriptor of one non-lighting device property (<c>orlum_core::PropertySpec</c>).</summary>
public sealed record PropertySpec
{
    public string Id { get; init; } = "";
    public PropertyGroup Group { get; init; } = PropertyGroup.Unknown;
    public string Label { get; init; } = "";
    public PropertyAccess Access { get; init; } = PropertyAccess.Read;
    public PropertyType Type { get; init; } = PropertyType.Unknown;
    public double? Min { get; init; }
    public double? Max { get; init; }
    public double? Step { get; init; }
    public PropertyUnit? Unit { get; init; }
    public IReadOnlyList<PropertyOption> Options { get; init; } = [];
    public bool Volatile { get; init; }
    public PropertyPersistence Persistence { get; init; } = PropertyPersistence.None;
    public string? Hint { get; init; }

    /// <summary>True when <see cref="Access"/> is <see cref="PropertyAccess.ReadWrite"/>.</summary>
    [JsonIgnore]
    public bool IsWritable => Access == PropertyAccess.ReadWrite;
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
    /// <summary>Optional driver-supplied stable model key (e.g. a board name).</summary>
    public string? Model { get; init; }
    /// <summary>Optional firmware version text reported by the driver.</summary>
    public string? FirmwareVersion { get; init; }
    /// <summary>Non-lighting property descriptors; empty for lighting-only devices.</summary>
    public IReadOnlyList<PropertySpec> Properties { get; init; } = [];
    /// <summary>Its driver was written from protocol notes and has not been confirmed on real hardware.</summary>
    public bool Experimental { get; init; }
    /// <summary>The driver behind it (for a graphics card the one of its lights); null from an older service.</summary>
    public string? Driver { get; init; }
    /// <summary><see cref="Driver"/> is switched off: the service leaves the device (or a graphics card's lights) alone.</summary>
    public bool SwitchedOff { get; init; }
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

/// <summary>Colour preview of a saved profile: 1–16 representative <c>#rrggbb</c> colours with brightness applied.</summary>
public sealed record ProfilePreview
{
    public IReadOnlyList<string> Colors { get; init; } = [];
    public bool LightsOn { get; init; }
    /// <summary>What the lit devices show, when all of them show the same.</summary>
    public ProfileLook? Look { get; init; }
}

/// <summary>A source with its brightness.</summary>
public sealed record ProfileLook
{
    public required Source Source { get; init; }
    public float Brightness { get; init; } = 1;
}

/// <summary>
/// Three-state patch field for <c>profiles.set_meta</c>: <see cref="Unchanged"/> omits the field from JSON,
/// <see cref="Clear"/> sends explicit <c>null</c> to clear the stored metadata, and <see cref="Set"/> sets a value.
/// </summary>
[SuppressMessage("Design", "CA1000", Justification = "Unchanged/Clear/Set are the intended three-state factory API (like Nullable<T>); a non-generic home would lose the typed call sites.")]
public readonly record struct MetaField<T>
{
    private readonly bool _hasValue;

    private MetaField(bool isSpecified, bool hasValue, T? value)
    {
        IsSpecified = isSpecified;
        _hasValue = hasValue;
        Value = value;
    }

    /// <summary>True when the field will be included in the request (either <see cref="Set"/> or <see cref="Clear"/>).</summary>
    public bool IsSpecified { get; }

    /// <summary>True when the field will be serialized as explicit <c>null</c> to clear the stored value.</summary>
    public bool IsClear => IsSpecified && !_hasValue;

    /// <summary>Value to set (meaningful only when <see cref="IsSpecified"/> is true and <see cref="IsClear"/> is false).</summary>
    public T? Value { get; }

    /// <summary>Leave the stored metadata value untouched.</summary>
    public static MetaField<T> Unchanged => default;

    /// <summary>Clear the stored metadata value (serializes as <c>null</c>).</summary>
    public static MetaField<T> Clear => new(true, false, default);

    /// <summary>Set the stored metadata value (a null reference maps to <see cref="Clear"/>).</summary>
    public static MetaField<T> Set(T value) => value is null ? Clear : new(true, true, value);

    public static implicit operator MetaField<T>(T value) => Set(value);
}

public sealed record ProfileSummary
{
    public string Name { get; init; } = "";
    public string Modified { get; init; } = "";
    public int? DeviceCount { get; init; }
    public bool? Valid { get; init; }
    public string? Error { get; init; }
    /// <summary>Human-readable profile name from <c>[meta]</c> (null when unset).</summary>
    public string? DisplayName { get; init; }
    /// <summary>Profile icon id (see <see cref="ProfileIcons"/>).</summary>
    public string? Icon { get; init; }
    /// <summary>Optional sort key; lower values appear first.</summary>
    public int? Order { get; init; }
    /// <summary>Colour preview computed by the daemon (valid profiles only).</summary>
    public ProfilePreview? Preview { get; init; }
}

public sealed record ProfilesListResult
{
    public IReadOnlyList<ProfileSummary> Profiles { get; init; } = [];
}

/// <summary>A look that comes with Orlum (<c>profiles.ready_made</c>); <c>profiles.add</c> saves it under its name.</summary>
public sealed record ReadyMadeProfile
{
    public string Name { get; init; } = "";
    public string DisplayName { get; init; } = "";
    /// <summary>One short line on how it looks.</summary>
    public string Description { get; init; } = "";
    /// <summary>Profile icon id (see <see cref="ProfileIcons"/>).</summary>
    public string Icon { get; init; } = "";
    /// <summary>What every light shows.</summary>
    public required Source Source { get; init; }
    public float Brightness { get; init; } = 1;
}

public sealed record ProfilesReadyMadeResult
{
    public IReadOnlyList<ReadyMadeProfile> Profiles { get; init; } = [];
}

/// <summary>Names saved by <c>profiles.add</c>, and those left alone because a profile has that name.</summary>
public sealed record ProfilesAddResult
{
    public IReadOnlyList<string> Created { get; init; } = [];
    public IReadOnlyList<string> Skipped { get; init; } = [];
}

public sealed record ProfilesSaveResult
{
    public string Name { get; init; } = "";
    public bool Overwritten { get; init; }
}

// ---------------------------------------------------------------- properties

/// <summary>Current property values of one device in <c>properties.get</c>.</summary>
public sealed record DeviceProperties
{
    public string Id { get; init; } = "";
    /// <summary>Property id → untagged JSON value (bool, number or string).</summary>
    public IReadOnlyDictionary<string, JsonElement> Values { get; init; } = new Dictionary<string, JsonElement>();
    /// <summary>Requested property ids the device could not read right now.</summary>
    public IReadOnlyList<string> Unavailable { get; init; } = [];
    /// <summary>The last value the daemon read of each unavailable id it read before.</summary>
    public IReadOnlyDictionary<string, LastReading>? Last { get; init; }
}

/// <summary>A value read earlier, in <see cref="DeviceProperties.Last"/>.</summary>
public sealed record LastReading
{
    public JsonElement Value { get; init; }
    public DateTimeOffset At { get; init; }
}

/// <summary>Result of <c>properties.get</c>.</summary>
public sealed record PropertiesGetResult
{
    public IReadOnlyList<DeviceProperties> Devices { get; init; } = [];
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

// ---------------------------------------------------------------- protocol packs

/// <summary>A connected device a driver or pack handles.</summary>
public sealed record DriverDevice
{
    public required string Id { get; init; }
    public string Name { get; init; } = "";
    public DeviceStatus Status { get; init; }
    public string? Hint { get; init; }
}

/// <summary>A protocol pack somebody added to this PC (<c>packs.list</c>).</summary>
public sealed record PackEntry
{
    public const string TrialState = "trial";

    public required string Id { get; init; }
    public string Name { get; init; } = "";
    public string Vendor { get; init; } = "";
    /// <summary><c>trial</c> (in memory, ends by itself) or <c>kept</c>.</summary>
    public string State { get; init; } = "";
    public bool Enabled { get; init; }
    /// <summary>What its author says about the source of the bytes; not verified.</summary>
    public string Notes { get; init; } = "";
    /// <summary>SHA-256 of its text.</summary>
    public string Hash { get; init; } = "";
    public long? SecondsLeft { get; init; }
    public IReadOnlyList<DriverDevice> Devices { get; init; } = [];

    [JsonIgnore]
    public bool IsTrial => State == TrialState;
}

public sealed record PacksListResult
{
    public IReadOnlyList<PackEntry> Packs { get; init; } = [];
}

// ---------------------------------------------------------------- notifications

/// <summary>Base type of server notifications. Unknown notification methods are dropped by the client.</summary>
public abstract record OrlumNotification(string Method);

public sealed record DeviceAddedNotification(DeviceSummary Device) : OrlumNotification(EventNames.DeviceAdded);

public sealed record DeviceChangedNotification(DeviceSummary Device) : OrlumNotification(EventNames.DeviceChanged);

public sealed record DeviceRemovedNotification(string Id) : OrlumNotification(EventNames.DeviceRemoved);

public sealed record DeviceErrorNotification(string Id, string Code, string Message) : OrlumNotification(EventNames.DeviceError);

/// <summary><c>state.changed</c>: a device's desired source (null = unmanaged) and brightness changed.</summary>
public sealed record StateChangedNotification(string Id, Source? Source, float Brightness) : OrlumNotification(EventNames.StateChanged);

public sealed record ProfileChangedNotification(string Name, ProfileAction Action) : OrlumNotification(EventNames.ProfileChanged);

/// <summary><c>property.changed</c>: one or more property values changed on a device.</summary>
public sealed record PropertyChangedNotification(string Id, IReadOnlyDictionary<string, JsonElement> Values)
    : OrlumNotification(EventNames.PropertyChanged);
