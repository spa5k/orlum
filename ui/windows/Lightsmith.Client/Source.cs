// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using System.Text.Json;
using System.Text.Json.Serialization;

namespace Lightsmith.Client;

/// <summary>
/// A device's desired lighting source (<c>lightsmith_core::Source</c>), internally tagged by <c>kind</c>:
/// <c>{"kind":"static","colors":["#ff0000"]}</c>, <c>{"kind":"hardware_mode","mode_name":..,"params":{..}}</c>,
/// <c>{"kind":"effect","effect_id":..,"params":{..}}</c>, <c>{"kind":"off"}</c>, <c>{"kind":"external"}</c>.
/// A device that was never targeted has no source (<c>null</c>, "unmanaged").
/// </summary>
public abstract record Source(string Kind)
{
    /// <summary>Short human-readable description, e.g. "Static #ff0000" or "Effect rainbow-wave".</summary>
    public abstract string Describe();
}

/// <summary><c>{"kind":"off"}</c></summary>
public sealed record OffSource() : Source("off")
{
    public override string Describe() => "Off";
}

/// <summary><c>{"kind":"static","colors":[..]}</c>: one colour for all LEDs, or one per LED. Colours are <c>#rrggbb</c>.</summary>
public sealed record StaticSource(IReadOnlyList<string> Colors) : Source("static")
{
    public override string Describe() => Colors.Count switch
    {
        0 => "Static",
        _ when Colors.All(c => string.Equals(c, Colors[0], StringComparison.OrdinalIgnoreCase)) => $"Static {Colors[0]}",
        _ => $"Static ({Colors.Count} colours)",
    };
}

/// <summary><c>{"kind":"hardware_mode","mode_name":..,"params":{speed?,brightness?,colors?,direction?}}</c></summary>
public sealed record HardwareModeSource(string ModeName, ModeSettings Params) : Source("hardware_mode")
{
    public override string Describe() => $"Mode {ModeName}";
}

/// <summary><c>{"kind":"effect","effect_id":..,"params":{key: ParamValue}}</c>; params are raw JSON values.</summary>
public sealed record EffectSource(string EffectId, IReadOnlyDictionary<string, JsonElement> Params) : Source("effect")
{
    public override string Describe() => $"Effect {EffectId}";
}

/// <summary><c>{"kind":"external"}</c> (reserved, unused in the MVP).</summary>
public sealed record ExternalSource() : Source("external")
{
    public override string Describe() => "External";
}

/// <summary>A source kind this client does not know; <see cref="Raw"/> keeps the original JSON.</summary>
public sealed record UnknownSource(string UnknownKind, JsonElement Raw) : Source(UnknownKind)
{
    public override string Describe() => UnknownKind;
}

internal sealed class SourceConverter : JsonConverter<Source>
{
    public override Source? Read(ref Utf8JsonReader reader, Type typeToConvert, JsonSerializerOptions options)
    {
        if (reader.TokenType == JsonTokenType.Null)
        {
            return null;
        }
        using var doc = JsonDocument.ParseValue(ref reader);
        var el = doc.RootElement;
        var kind = el.TryGetProperty("kind", out var k) && k.ValueKind == JsonValueKind.String ? k.GetString()! : "";
        switch (kind)
        {
            case "off":
                return new OffSource();
            case "external":
                return new ExternalSource();
            case "static":
            {
                var colors = el.TryGetProperty("colors", out var c) && c.ValueKind == JsonValueKind.Array
                    ? c.EnumerateArray().Select(x => x.GetString() ?? "").ToList()
                    : [];
                return new StaticSource(colors);
            }
            case "hardware_mode":
            {
                var name = el.TryGetProperty("mode_name", out var n) ? n.GetString() ?? "" : "";
                var p = el.TryGetProperty("params", out var pe) && pe.ValueKind == JsonValueKind.Object
                    ? pe.Deserialize<ModeSettings>(options) ?? new ModeSettings()
                    : new ModeSettings();
                return new HardwareModeSource(name, p);
            }
            case "effect":
            {
                var id = el.TryGetProperty("effect_id", out var n) ? n.GetString() ?? "" : "";
                var p = new Dictionary<string, JsonElement>();
                if (el.TryGetProperty("params", out var pe) && pe.ValueKind == JsonValueKind.Object)
                {
                    foreach (var prop in pe.EnumerateObject())
                    {
                        p[prop.Name] = prop.Value.Clone();
                    }
                }
                return new EffectSource(id, p);
            }
            default:
                return new UnknownSource(kind, el.Clone());
        }
    }

    public override void Write(Utf8JsonWriter writer, Source value, JsonSerializerOptions options)
    {
        if (value is UnknownSource u)
        {
            u.Raw.WriteTo(writer);
            return;
        }
        writer.WriteStartObject();
        writer.WriteString("kind", value.Kind);
        switch (value)
        {
            case StaticSource s:
                writer.WritePropertyName("colors");
                JsonSerializer.Serialize(writer, s.Colors, options);
                break;
            case HardwareModeSource h:
                writer.WriteString("mode_name", h.ModeName);
                writer.WritePropertyName("params");
                JsonSerializer.Serialize(writer, h.Params, options);
                break;
            case EffectSource e:
                writer.WriteString("effect_id", e.EffectId);
                writer.WritePropertyName("params");
                JsonSerializer.Serialize(writer, e.Params, options);
                break;
        }
        writer.WriteEndObject();
    }
}
