// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Services;
using Orlum.Client;

namespace Orlum.App.Tests.Core;

public sealed class NavigationModelTests
{
    [Fact]
    public void Build_HasTheSameShortSidebarHoweverManyDevicesThereAre()
    {
        var entries = NavigationModel.Build(
        [
            ("zzz", false), (DeviceKinds.System, false), (DeviceKinds.LedStrip, true),
            (DeviceKinds.Motherboard, true), (DeviceKinds.Mouse, false), (DeviceKinds.Keyboard, false),
        ]);
        Assert.Equal(
            [NavKeys.Home, NavKeys.Devices, NavKeys.Lighting, NavKeys.Profiles, NavKeys.Health, NavKeys.Settings],
            entries.Select(e => e.Key));
        Assert.Equal(NavGroup.Footer, entries[^1].Group);
    }

    [Fact]
    public void Build_LeavesOutLightingAndSystemWhenNothingNeedsThem()
    {
        string[] expected = [NavKeys.Home, NavKeys.Devices, NavKeys.Profiles, NavKeys.Settings];
        Assert.Equal(expected, NavigationModel.Build([(DeviceKinds.Headset, false)]).Select(e => e.Key));
        Assert.Equal(expected, NavigationModel.Build([]).Select(e => e.Key));
    }

    [Fact]
    public void KindOrder_PutsTheMostUsedKindsFirstAndUnknownKindsLast()
    {
        string[] kinds = ["zzz", DeviceKinds.Dram, DeviceKinds.Gpu, DeviceKinds.Keyboard, DeviceKinds.Mouse];
        Assert.Equal([DeviceKinds.Mouse, DeviceKinds.Keyboard, DeviceKinds.Gpu, DeviceKinds.Dram, "zzz"], kinds.OrderBy(NavigationModel.KindOrder));
    }

    [Fact]
    public void NavKeys_RoundTripKinds()
    {
        Assert.Equal(DeviceKinds.FanHub, NavKeys.KindOf(NavKeys.ForKind(DeviceKinds.FanHub)));
        Assert.Null(NavKeys.KindOf(NavKeys.Settings));
    }

    [Fact]
    public void NavKeys_DevicePagesBelongToDevices()
    {
        Assert.Equal(NavKeys.Devices, NavKeys.ParentOf(NavKeys.PageFor(DeviceKinds.Mouse)));
        Assert.Equal(NavKeys.Devices, NavKeys.ParentOf(NavKeys.AddDevice));
        Assert.Equal(NavKeys.Health, NavKeys.ParentOf(NavKeys.PageFor(DeviceKinds.System)));
        Assert.Equal(NavKeys.Profiles, NavKeys.ParentOf(NavKeys.Profiles));
    }
}
