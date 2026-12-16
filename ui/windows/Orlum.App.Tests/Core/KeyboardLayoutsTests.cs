// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Services;

namespace Orlum.App.Tests.Core;

public sealed class KeyboardLayoutsTests
{
    [Theory]
    [InlineData("Key: Escape", "esc")]
    [InlineData("Key: A", "a")]
    [InlineData("  KEY:   Caps   Lock ", "caps lock")]
    [InlineData("Keypad 7", "numpad 7")]
    [InlineData("Num Pad Plus", "numpad +")]
    [InlineData("Number Pad Return", "numpad enter")]
    [InlineData("Num Lock", "num lock")]
    [InlineData("NumLock", "num lock")]
    [InlineData("Left Arrow", "left")]
    [InlineData("Logo", "logo")]
    public void Normalize_MapsDriverNamesToKeyIds(string ledName, string expected) =>
        Assert.Equal(expected, KeyboardLayouts.Normalize(ledName));

    [Theory]
    [InlineData(KeyboardForm.Full, "numpad 5", "print screen", "f1", "up")]
    [InlineData(KeyboardForm.Compact96, "numpad 5", "f1", "up")]
    [InlineData(KeyboardForm.Tenkeyless, "insert", "f1", "up")]
    [InlineData(KeyboardForm.Compact75, "f1", "up")]
    [InlineData(KeyboardForm.Compact65, "up")]
    [InlineData(KeyboardForm.Compact60, "a")]
    public void Detect_ReadsTheFormFromTellingKeys(KeyboardForm expected, params string[] ids) =>
        Assert.Equal(expected, KeyboardLayouts.Detect(ids.ToHashSet()));

    [Theory]
    [InlineData(KeyboardForm.Full)]
    [InlineData(KeyboardForm.Compact96)]
    [InlineData(KeyboardForm.Tenkeyless)]
    [InlineData(KeyboardForm.Compact75)]
    [InlineData(KeyboardForm.Compact65)]
    [InlineData(KeyboardForm.Compact60)]
    public void EveryDrawnLayout_IsDetectedAsItsOwnForm(KeyboardForm form)
    {
        var layout = KeyboardLayouts.Layout(form);
        Assert.True(layout.Count >= KeyboardLayouts.MinRecognisedKeys);
        Assert.Equal(form, KeyboardLayouts.Detect(layout.SelectMany(k => k.Ids).ToHashSet()));
        var (w, h) = KeyboardLayouts.Size(form);
        Assert.All(layout, k => Assert.True(k.X >= 0 && k.Y >= 0 && k.X + k.W <= w + 1e-9 && k.Y + k.H <= h + 1e-9, k.Id));
    }

    [Theory]
    [InlineData("up", "Up arrow", "↑")]
    [InlineData("numpad 7", "Numpad 7", "7")]
    [InlineData("numpad /", "Numpad Slash", "/")]
    [InlineData("f12", "F12", "F12")]
    [InlineData("left shift", "Left Shift", "Shift")]
    [InlineData("esc", "Escape", "Esc")]
    [InlineData("w", "W", "W")]
    public void SpokenNameAndLegend(string id, string spoken, string legend)
    {
        Assert.Equal(spoken, KeyboardLayouts.SpokenName(id));
        Assert.Equal(legend, KeyboardLayouts.Legend(id));
    }
}
