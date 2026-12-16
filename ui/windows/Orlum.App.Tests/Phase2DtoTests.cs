// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//
// Round-trip tests for the phase 2 DTOs of task 1.2 (redesign-windows-ui task 1.3). Wire names come from
// openspec/config.yaml ("Phase 2 contracts") and crates/orlum-proto/src/types.rs; the samples below are
// shaped like what the daemon's serde types emit (snake_case, optional fields omitted when absent).
using System.Text.Json;
using System.Text.Json.Nodes;
using Orlum.Client;

namespace Orlum.App.Tests;

public sealed class Phase2DtoTests
{
    private static readonly JsonSerializerOptions Json = OrlumJson.Options;

    private static T RoundTrip<T>(T value)
    {
        var text = JsonSerializer.Serialize(value, Json);
        return JsonSerializer.Deserialize<T>(text, Json)!;
    }

    private static JsonNode Node(string json) => JsonNode.Parse(json)!;

    // ------------------------------------------------------------------ device records

    private const string DeviceSample = """
        {
          "id": "hid:1532:00b7:0",
          "kind": "mouse",
          "vendor": "Example",
          "name": "Example Mouse",
          "location": "hid:1532:00b7:0",
          "status": "ok",
          "zones": [{ "name": "logo", "shape": "single", "led_count": 1 }],
          "modes": [],
          "caps": { "direct": true, "per_led": false, "hardware_brightness": false, "resizable_zones": false,
                    "save_to_flash": false, "hardware_modes": false, "output_format": "rgb" },
          "min_frame_interval_ms": 16,
          "model": "example_mouse_v2",
          "firmware_version": "1.02.03",
          "properties": [
            { "id": "battery.level", "group": "battery", "label": "Battery", "access": "read", "type": "number",
              "min": 0.0, "max": 100.0, "unit": "percent", "volatile": true, "persistence": "none" },
            { "id": "pointer.dpi", "group": "pointer", "label": "Sensitivity", "access": "read_write",
              "type": "number", "min": 100.0, "max": 26000.0, "step": 50.0, "unit": "dpi", "volatile": false,
              "persistence": "device", "hint": "Higher values move the pointer further." },
            { "id": "connection.type", "group": "connection", "label": "Connection", "access": "read",
              "type": "enum", "options": [{ "value": "usb", "label": "USB" },
                                          { "value": "wireless_2g4", "label": "2.4 GHz wireless" }],
              "volatile": false, "persistence": "none" },
            { "id": "mic.mute", "group": "microphone", "label": "Mute", "access": "read_write", "type": "bool",
              "volatile": false, "persistence": "daemon" }
          ]
        }
        """;

    [Fact]
    public void ADeviceIsExperimentalOnlyWhenTheServiceSaysSo()
    {
        Assert.False(JsonSerializer.Deserialize<DeviceSummary>(DeviceSample, Json)!.Experimental);

        var sample = Node(DeviceSample);
        sample["experimental"] = true;
        Assert.True(sample.Deserialize<DeviceSummary>(Json)!.Experimental);
    }

    [Fact]
    public void DeviceSummary_reads_daemon_sample_with_phase2_fields()
    {
        var d = JsonSerializer.Deserialize<DeviceSummary>(DeviceSample, Json)!;

        Assert.Equal("example_mouse_v2", d.Model);
        Assert.Equal("1.02.03", d.FirmwareVersion);
        Assert.Equal(DeviceStatus.Ok, d.Status);
        Assert.Equal(4, d.Properties.Count);

        var battery = d.Properties[0];
        Assert.Equal(PropertyIds.BatteryLevel, battery.Id);
        Assert.Equal(PropertyGroup.Battery, battery.Group);
        Assert.Equal(PropertyAccess.Read, battery.Access);
        Assert.Equal(PropertyType.Number, battery.Type);
        Assert.Equal(PropertyUnit.Percent, battery.Unit);
        Assert.Equal(0.0, battery.Min);
        Assert.Equal(100.0, battery.Max);
        Assert.Null(battery.Step);
        Assert.True(battery.Volatile);
        Assert.Equal(PropertyPersistence.None, battery.Persistence);
        Assert.False(battery.IsWritable);

        var dpi = d.Properties[1];
        Assert.True(dpi.IsWritable);
        Assert.Equal(50.0, dpi.Step);
        Assert.Equal(PropertyUnit.Dpi, dpi.Unit);
        Assert.Equal(PropertyPersistence.Device, dpi.Persistence);
        Assert.Equal("Higher values move the pointer further.", dpi.Hint);

        var conn = d.Properties[2];
        Assert.Equal(PropertyType.Enum, conn.Type);
        Assert.Null(conn.Unit);
        Assert.Equal(["usb", "wireless_2g4"], conn.Options.Select(o => o.Value));
        Assert.Equal("2.4 GHz wireless", conn.Options[1].Label);

        var mute = d.Properties[3];
        Assert.Equal(PropertyGroup.Microphone, mute.Group);
        Assert.Equal(PropertyType.Bool, mute.Type);
        Assert.Equal(PropertyPersistence.Daemon, mute.Persistence);
    }

    [Fact]
    public void DeviceSummary_round_trips_and_writes_wire_names()
    {
        var d = JsonSerializer.Deserialize<DeviceSummary>(DeviceSample, Json)!;
        var back = RoundTrip(d);

        Assert.Equal(d.Model, back.Model);
        Assert.Equal(d.FirmwareVersion, back.FirmwareVersion);
        Assert.Equal(d.Properties.Count, back.Properties.Count);
        for (var i = 0; i < d.Properties.Count; i++)
        {
            var (a, b) = (d.Properties[i], back.Properties[i]);
            Assert.Equal(a with { Options = [] }, b with { Options = [] });
            Assert.Equal(a.Options, b.Options);
        }

        var node = JsonSerializer.SerializeToNode(d, Json)!;
        Assert.Equal("example_mouse_v2", (string?)node["model"]);
        Assert.Equal("1.02.03", (string?)node["firmware_version"]);
        var dpi = node["properties"]![1]!;
        Assert.Equal("read_write", (string?)dpi["access"]);
        Assert.Equal("number", (string?)dpi["type"]);
        Assert.Equal("dpi", (string?)dpi["unit"]);
        Assert.Equal("device", (string?)dpi["persistence"]);
        Assert.Equal("pointer", (string?)dpi["group"]);
        Assert.Equal("wireless_2g4", (string?)node["properties"]![2]!["options"]![1]!["value"]);
    }

    [Fact]
    public void DeviceSummary_without_phase2_fields_uses_defaults()
    {
        // A phase 1 daemon omits model, firmware_version and properties.
        const string old = """
            { "id": "virtual:strip0", "kind": "led_strip", "vendor": "Orlum", "name": "Strip",
              "location": "virtual", "status": "ok", "zones": [], "modes": [], "caps": {}, "min_frame_interval_ms": 0 }
            """;
        var d = JsonSerializer.Deserialize<DeviceSummary>(old, Json)!;
        Assert.Null(d.Model);
        Assert.Null(d.FirmwareVersion);
        Assert.Empty(d.Properties);

        var node = JsonSerializer.SerializeToNode(d, Json)!.AsObject();
        Assert.False(node.ContainsKey("model"));
        Assert.False(node.ContainsKey("firmware_version"));
    }

    [Fact]
    public void PropertySpec_unknown_group_unit_and_type_fall_back()
    {
        const string newer = """
            { "id": "rgb.sync", "group": "lighting_sync", "label": "Sync", "access": "read_write", "type": "color",
              "unit": "lux", "volatile": false, "persistence": "cloud" }
            """;
        var p = JsonSerializer.Deserialize<PropertySpec>(newer, Json)!;
        Assert.Equal(PropertyGroup.Unknown, p.Group);
        Assert.Equal(PropertyUnit.Unknown, p.Unit);
        Assert.Equal(PropertyType.Unknown, p.Type);
        Assert.Equal(PropertyPersistence.None, p.Persistence);
    }

    // ------------------------------------------------------------------ properties.get / properties.set

    [Fact]
    public void PropertiesGet_params_match_wire_shape()
    {
        // Same anonymous shape OrlumClient.GetPropertiesAsync sends.
        string? selector = "kind:mouse";
        string[]? ids = ["battery.level", "pointer.dpi"];
        var json = JsonSerializer.SerializeToNode(new { selector, ids }, Json);
        Assert.True(JsonNode.DeepEquals(Node("""{"selector":"kind:mouse","ids":["battery.level","pointer.dpi"]}"""), json));

        // Both fields are optional on the wire (PropertiesGetParams): nulls are omitted.
        selector = null;
        ids = null;
        Assert.Equal("{}", JsonSerializer.Serialize(new { selector, ids }, Json));
    }

    [Fact]
    public void PropertiesGet_result_reads_daemon_sample_and_round_trips()
    {
        const string sample = """
            { "devices": [
                { "id": "hid:1532:00b7:0",
                  "values": { "battery.level": 87.0, "mic.mute": false, "connection.type": "wireless_2g4" },
                  "unavailable": ["pointer.dpi"] },
                { "id": "os:0000:0000:host", "values": { "temp.cpu": 41.5 } }
            ] }
            """;
        var r = JsonSerializer.Deserialize<PropertiesGetResult>(sample, Json)!;

        Assert.Equal(2, r.Devices.Count);
        var mouse = r.Devices[0];
        Assert.Equal("hid:1532:00b7:0", mouse.Id);
        Assert.Equal(87.0, mouse.Values["battery.level"].GetDouble());
        Assert.False(mouse.Values["mic.mute"].GetBoolean());
        Assert.Equal("wireless_2g4", mouse.Values["connection.type"].GetString());
        Assert.Equal(["pointer.dpi"], mouse.Unavailable);
        // `unavailable` defaults to empty when the daemon leaves it out.
        Assert.Empty(r.Devices[1].Unavailable);

        // Property ids are dictionary keys and must keep their dots (no naming policy on keys).
        var back = RoundTrip(r);
        Assert.Equal(mouse.Values.Keys.Order(), back.Devices[0].Values.Keys.Order());
        Assert.True(JsonNode.DeepEquals(Node(sample)["devices"]![0], JsonSerializer.SerializeToNode(back, Json)!["devices"]![0]));
        Assert.Equal(41.5, back.Devices[1].Values["temp.cpu"].GetDouble());
    }

    [Fact]
    public void PropertiesGet_result_reads_last_readings_of_unavailable_properties()
    {
        const string sample = """
            { "devices": [
                { "id": "hid:093a:522c:0", "values": {}, "unavailable": ["battery.level"],
                  "last": { "battery.level": { "value": 67.0, "at": "2026-12-13T16:05:00.5Z" } } },
                { "id": "os:0000:0000:host", "values": {} }
            ] }
            """;
        var r = JsonSerializer.Deserialize<PropertiesGetResult>(sample, Json)!;

        var last = r.Devices[0].Last!["battery.level"];
        Assert.Equal(67.0, last.Value.GetDouble());
        Assert.Equal(new DateTimeOffset(2026, 12, 13, 16, 5, 0, 500, TimeSpan.Zero), last.At);
        // Older daemons, and devices with nothing to add, leave `last` out.
        Assert.Null(r.Devices[1].Last);
    }

    [Fact]
    public void PropertiesSet_params_match_wire_shape()
    {
        // Same anonymous shape OrlumClient.SetPropertiesAsync sends; values are untagged ParamValues.
        var selector = "hid:1532:00b7:0";
        IReadOnlyDictionary<string, object?> values = new Dictionary<string, object?>
        {
            ["pointer.dpi"] = 1600,
            ["mic.mute"] = true,
            ["audio.eq_preset"] = "bass_boost",
            ["power.auto_off_minutes"] = 7.5,
        };
        var json = JsonSerializer.SerializeToNode(new { selector, values }, Json);
        var expected = Node("""
            { "selector": "hid:1532:00b7:0",
              "values": { "pointer.dpi": 1600, "mic.mute": true, "audio.eq_preset": "bass_boost",
                          "power.auto_off_minutes": 7.5 } }
            """);
        Assert.True(JsonNode.DeepEquals(expected, json), json!.ToJsonString());
    }

    [Fact]
    public void PropertiesSet_result_is_the_mutation_result_shape()
    {
        const string sample = """
            { "devices": [
                { "id": "hid:1532:00b7:0", "outcome": "applied" },
                { "id": "hid:046d:c539:0", "outcome": "failed", "code": "invalid_params",
                  "message": "pointer.dpi 99999 is out of range (100-26000)" }
            ] }
            """;
        var r = JsonSerializer.Deserialize<MutationResult>(sample, Json)!;
        Assert.Equal(Outcome.Applied, r.Devices[0].Outcome);
        Assert.Null(r.Devices[0].Code);
        Assert.Equal(Outcome.Failed, r.Devices[1].Outcome);
        Assert.Equal(ErrorCodes.InvalidParams, r.Devices[1].Code);
        Assert.True(r.AnySucceeded);

        var back = RoundTrip(r);
        Assert.Equal(r.Devices, back.Devices);
        Assert.True(JsonNode.DeepEquals(Node(sample)["devices"], JsonSerializer.SerializeToNode(back, Json)!["devices"]));
    }

    // ------------------------------------------------------------------ property.changed

    [Fact]
    public void PropertyChanged_notification_reads_daemon_params()
    {
        const string @params = """{ "id": "hid:1532:00b7:0", "values": { "battery.level": 86.0, "battery.charging": true } }""";
        var n = JsonSerializer.Deserialize<PropertyChangedNotification>(@params, Json)!;

        Assert.Equal(EventNames.PropertyChanged, n.Method);
        Assert.Equal("property.changed", n.Method);
        Assert.Equal("hid:1532:00b7:0", n.Id);
        Assert.Equal(86.0, n.Values["battery.level"].GetDouble());
        Assert.True(n.Values["battery.charging"].GetBoolean());

        var back = RoundTrip(n);
        Assert.Equal(n.Id, back.Id);
        Assert.Equal(n.Values.Keys.Order(), back.Values.Keys.Order());
        var node = JsonSerializer.SerializeToNode(back, Json)!;
        Assert.True(JsonNode.DeepEquals(Node(@params)["values"], node["values"]));
    }

    // ------------------------------------------------------------------ profiles (scenes)

    [Fact]
    public void ProfileSummary_reads_daemon_sample_with_scene_fields_and_round_trips()
    {
        const string sample = """
            { "name": "evening", "modified": "2026-12-12T18:30:00Z", "device_count": 3, "valid": true,
              "display_name": "Evening", "icon": "moon", "order": 2,
              "preview": { "colors": ["#ff8800", "#220044"], "lights_on": true } }
            """;
        var p = JsonSerializer.Deserialize<ProfileSummary>(sample, Json)!;

        Assert.Equal("evening", p.Name);
        Assert.Equal(3, p.DeviceCount);
        Assert.True(p.Valid);
        Assert.Equal("Evening", p.DisplayName);
        Assert.Equal("moon", p.Icon);
        Assert.Equal(2, p.Order);
        Assert.NotNull(p.Preview);
        Assert.Equal(["#ff8800", "#220044"], p.Preview!.Colors);
        Assert.True(p.Preview.LightsOn);

        var back = RoundTrip(p);
        Assert.Equal(p with { Preview = null }, back with { Preview = null });
        Assert.Equal(p.Preview.Colors, back.Preview!.Colors);
        Assert.True(JsonNode.DeepEquals(Node(sample), JsonSerializer.SerializeToNode(back, Json)));
    }

    [Fact]
    public void ProfileSummary_without_meta_omits_optional_fields()
    {
        const string sample = """{ "name": "broken", "modified": "2026-12-12T18:30:00Z", "valid": false, "error": "bad toml" }""";
        var p = JsonSerializer.Deserialize<ProfileSummary>(sample, Json)!;
        Assert.Null(p.DisplayName);
        Assert.Null(p.Icon);
        Assert.Null(p.Order);
        Assert.Null(p.Preview);
        Assert.True(JsonNode.DeepEquals(Node(sample), JsonSerializer.SerializeToNode(p, Json)));
    }

    [Fact]
    public void ProfilesSetMeta_result_is_a_profile_summary_and_updated_action_is_known()
    {
        var p = JsonSerializer.Deserialize<ProfileSummary>(
            """{ "name": "work", "modified": "2026-12-12T09:00:00Z", "display_name": "Work", "icon": "work" }""", Json)!;
        Assert.Equal("Work", p.DisplayName);
        Assert.Equal(SceneIcons.Work, p.Icon);

        // profile.changed gains the action `updated`.
        Assert.Equal(ProfileAction.Updated, JsonSerializer.Deserialize<ProfileAction>("\"updated\"", Json));
        Assert.Equal("\"updated\"", JsonSerializer.Serialize(ProfileAction.Updated, Json));
    }

    [Fact]
    public void MetaField_three_states_for_profiles_set_meta_params()
    {
        // profiles.set_meta {name, display_name?, icon?, order?}: absent = unchanged, null = clear, value = set.
        MetaField<string> unchanged = MetaField<string>.Unchanged;
        Assert.False(unchanged.IsSpecified);

        MetaField<string> clear = MetaField<string>.Clear;
        Assert.True(clear.IsSpecified);
        Assert.True(clear.IsClear);

        MetaField<int> set = 3;
        Assert.True(set.IsSpecified);
        Assert.False(set.IsClear);
        Assert.Equal(3, set.Value);

        // A null reference passed as a value means "clear", not "unchanged".
        MetaField<string> fromNull = MetaField<string>.Set(null!);
        Assert.True(fromNull.IsClear);
    }
}
