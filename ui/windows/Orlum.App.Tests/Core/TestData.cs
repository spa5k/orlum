// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Text.Json;
using Orlum.Client;

namespace Orlum.App.Tests.Core;

/// <summary>Small builders for the wire types the Orlum.App.Core tests feed in.</summary>
internal static class TestData
{
    public static ZoneSummary Zone(string name, int leds, string shape = "linear") =>
        new() { Name = name, LedCount = leds, Shape = shape };

    public static PropertySpec Spec(string id, PropertyGroup group, bool writable = false, PropertyType type = PropertyType.Number) =>
        new() { Id = id, Group = group, Access = writable ? PropertyAccess.ReadWrite : PropertyAccess.Read, Type = type, Label = id };

    public static Dictionary<string, JsonElement> Params(params (string Key, object Value)[] values) =>
        values.ToDictionary(v => v.Key, v => JsonSerializer.SerializeToElement(v.Value), StringComparer.Ordinal);

    public static EffectSource Effect(string id, params (string Key, object Value)[] values) => new(id, Params(values));
}
