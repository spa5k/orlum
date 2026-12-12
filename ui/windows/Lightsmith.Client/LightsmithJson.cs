// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using System.Text.Json;
using System.Text.Json.Serialization;

namespace Lightsmith.Client;

/// <summary>Shared <see cref="JsonSerializerOptions"/>: snake_case names, unknown members ignored, nulls omitted on write.</summary>
public static class LightsmithJson
{
    public static JsonSerializerOptions Options { get; } = Create();

    private static JsonSerializerOptions Create()
    {
        var o = new JsonSerializerOptions(JsonSerializerDefaults.General)
        {
            PropertyNamingPolicy = JsonNamingPolicy.SnakeCaseLower,
            DictionaryKeyPolicy = null,
            DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull,
            UnmappedMemberHandling = JsonUnmappedMemberHandling.Skip,
            NumberHandling = JsonNumberHandling.AllowNamedFloatingPointLiterals,
        };
        o.Converters.Add(new SourceConverter());
        o.Converters.Add(new TolerantEnumConverter<DeviceStatus>(DeviceStatus.Error));
        o.Converters.Add(new TolerantEnumConverter<Outcome>(Outcome.Failed));
        o.Converters.Add(new TolerantEnumConverter<ProfileAction>(ProfileAction.Unknown));
        o.Converters.Add(new TolerantEnumConverter<PropertyAccess>(PropertyAccess.Read));
        o.Converters.Add(new TolerantEnumConverter<PropertyPersistence>(PropertyPersistence.None));
        o.Converters.Add(new TolerantEnumConverter<PropertyType>(PropertyType.Unknown));
        o.Converters.Add(new TolerantEnumConverter<PropertyGroup>(PropertyGroup.Unknown));
        o.Converters.Add(new TolerantEnumConverter<PropertyUnit>(PropertyUnit.Unknown));
        o.MakeReadOnly(populateMissingResolver: true);
        return o;
    }
}

/// <summary>
/// snake_case string enum converter that maps unknown values to a fallback instead of throwing, so newer
/// daemons cannot break older UIs (mirrors <c>#[serde(other)]</c> on <c>DeviceStatus</c>).
/// </summary>
public sealed class TolerantEnumConverter<T>(T fallback) : JsonConverter<T> where T : struct, Enum
{
    private static readonly Dictionary<string, T> ByName =
        Enum.GetValues<T>().ToDictionary(v => JsonNamingPolicy.SnakeCaseLower.ConvertName(v.ToString()), v => v);

    private static readonly Dictionary<T, string> ToName = ByName.ToDictionary(kv => kv.Value, kv => kv.Key);

    public override T Read(ref Utf8JsonReader reader, Type typeToConvert, JsonSerializerOptions options)
    {
        if (reader.TokenType != JsonTokenType.String)
        {
            reader.Skip();
            return fallback;
        }
        return ByName.TryGetValue(reader.GetString() ?? "", out var v) ? v : fallback;
    }

    public override void Write(Utf8JsonWriter writer, T value, JsonSerializerOptions options) =>
        writer.WriteStringValue(ToName.TryGetValue(value, out var s) ? s : value.ToString());

    /// <summary>The wire (snake_case) name of <paramref name="value"/>, e.g. <c>access_denied</c>.</summary>
    public static string WireName(T value) => ToName.TryGetValue(value, out var s) ? s : value.ToString();
}
