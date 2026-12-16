// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Services;
using Orlum.Client;
using static Orlum.App.Tests.Core.TestData;

namespace Orlum.App.Tests.Core;

public sealed class DeviceSectionPlannerTests
{
    private static DevicePagePlan Plan(string kind, IReadOnlyList<ZoneSummary> zones, IReadOnlyList<PropertySpec> props,
        IReadOnlySet<string>? unavailable = null) =>
        DeviceSectionPlanner.Plan(kind, DeviceStatus.Ok, null, zones, props, unavailableProperties: unavailable);

    [Fact]
    public void NotOk_ShowsTheStatusAndPassesTheHintThrough()
    {
        var plan = DeviceSectionPlanner.Plan(DeviceKinds.LedStrip, DeviceStatus.Busy, "Close Other App", [Zone("z", 3)], []);
        Assert.Equal(DevicePageMode.StatusHint, plan.Mode);
        Assert.Empty(plan.Sections);
        Assert.Equal("In use by another app", plan.EmptyOrStatusState!.Title);
        Assert.Equal("Close Other App", plan.EmptyOrStatusState.Hint);
        Assert.DoesNotContain("Close Other App", plan.EmptyOrStatusState.Message, StringComparison.Ordinal);
    }

    [Fact]
    public void NotResponding_SaysWhatToDoAndNamesTheKind()
    {
        var plan = DeviceSectionPlanner.Plan(DeviceKinds.LedStrip, DeviceStatus.Error, "injected write failure", [Zone("z", 3)], []);
        Assert.Equal("Not responding", plan.EmptyOrStatusState!.Title);
        Assert.Contains("light strip", plan.EmptyOrStatusState.Message, StringComparison.Ordinal);
        Assert.Contains("plug it back in", plan.EmptyOrStatusState.Message, StringComparison.Ordinal);
        Assert.Equal("injected write failure", plan.EmptyOrStatusState.Hint);
    }

    [Fact]
    public void OfflineWirelessKeyboard_IsAsleepNotOffline()
    {
        var plan = DeviceSectionPlanner.Plan(DeviceKinds.Keyboard, DeviceStatus.Offline, null, [], [], deviceId: "hid:abc");
        Assert.Equal("Asleep", plan.EmptyOrStatusState!.Title);
        Assert.Equal("Asleep, press a key", plan.EmptyOrStatusState.Badge);

        var wired = DeviceSectionPlanner.Plan(DeviceKinds.Keyboard, DeviceStatus.Offline, null, [], [], deviceId: "wled:abc");
        Assert.Equal("Offline", wired.EmptyOrStatusState!.Title);
    }

    [Fact]
    public void NothingToShow_IsCantControlYet()
    {
        var plan = Plan(DeviceKinds.Other, [], []);
        Assert.Equal(DevicePageMode.CantControlYet, plan.Mode);
        Assert.True(plan.EmptyOrStatusState!.ShowHelpLink);
    }

    [Fact]
    public void WithoutLighting_ReadOnlyStatusReadingsGoIntoOneStatusSection()
    {
        var plan = Plan(DeviceKinds.Headset, [],
            [Spec("battery.level", PropertyGroup.Battery), Spec("audio.sidetone", PropertyGroup.Audio, writable: true), Spec("connection.link", PropertyGroup.Connection)]);
        Assert.Equal(DevicePageMode.Controls, plan.Mode);
        Assert.Equal([DeviceSectionKind.Status, DeviceSectionKind.Audio], plan.Sections.Select(s => s.Kind));
        Assert.Equal(["battery.level", "connection.link"], plan.Sections[0].Properties.Select(p => p.Id));
    }

    [Fact]
    public void WithLighting_SectionsFollowTheKindsOrder()
    {
        var props = new[] { Spec("battery.level", PropertyGroup.Battery), Spec("pointer.dpi", PropertyGroup.Pointer, writable: true) };
        Assert.Equal(
            [DeviceSectionKind.Lighting, DeviceSectionKind.Battery, DeviceSectionKind.Pointer],
            Plan(DeviceKinds.Keyboard, [Zone("keys", 10)], props).Sections.Select(s => s.Kind));
        Assert.Equal(
            [DeviceSectionKind.Pointer, DeviceSectionKind.Battery, DeviceSectionKind.Lighting],
            Plan(DeviceKinds.Mouse, [Zone("logo", 1)], props).Sections.Select(s => s.Kind));
    }

    [Fact]
    public void UnavailableSensorWithoutValue_IsLeftOut()
    {
        var sensor = Spec("gpu.temp", PropertyGroup.Sensors);
        var shown = Plan(DeviceKinds.Gpu, [], [sensor]);
        Assert.True(shown.HasCoolingReadings);
        Assert.Equal(DeviceSectionKind.Sensors, Assert.Single(shown.Sections).Kind);

        var hidden = Plan(DeviceKinds.Gpu, [], [sensor], new HashSet<string> { "gpu.temp" });
        Assert.Equal(DevicePageMode.CantControlYet, hidden.Mode);
        Assert.False(hidden.HasCoolingReadings);
    }

    [Fact]
    public void UnknownGroups_LandInOtherSettings()
    {
        Assert.Equal(DeviceSectionKind.Other, DeviceSectionPlanner.GroupToSection(PropertyGroup.Unknown));
        Assert.Equal("Other settings", DeviceSectionPlanner.SectionTitle(DeviceSectionKind.Other));
    }
}
