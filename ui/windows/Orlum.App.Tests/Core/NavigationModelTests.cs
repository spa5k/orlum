// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Services;
using Orlum.Client;

namespace Orlum.App.Tests.Core;

public sealed class NavigationModelTests
{
    [Fact]
    public void Build_OrdersTheSidebar()
    {
        var entries = NavigationModel.Build(
        [
            ("zzz", false), (DeviceKinds.System, false), (DeviceKinds.LedStrip, true),
            (DeviceKinds.Motherboard, true), (DeviceKinds.Mouse, false), (DeviceKinds.Keyboard, false),
        ]);
        Assert.Equal(
            [
                NavKeys.Home, NavKeys.Lighting, NavKeys.Scenes,
                "device:mouse", "device:keyboard", "device:led_strip", "device:zzz",
                NavKeys.Cooling, NavKeys.Health, NavKeys.AddDevice, NavKeys.Settings,
            ],
            entries.Select(e => e.Key));
        Assert.Equal(NavGroup.Devices, entries.Single(e => e.Key == "device:zzz").Group);
    }

    [Fact]
    public void Build_WithoutLightsOrDevices_KeepsTheFixedItemsOnly()
    {
        var entries = NavigationModel.Build([(DeviceKinds.Headset, false)]);
        Assert.Equal([NavKeys.Home, NavKeys.Scenes, "device:headset", NavKeys.AddDevice, NavKeys.Settings], entries.Select(e => e.Key));
        Assert.Equal([NavKeys.Home, NavKeys.Scenes, NavKeys.AddDevice, NavKeys.Settings], NavigationModel.Build([]).Select(e => e.Key));
    }

    [Fact]
    public void NavKeys_RoundTripKinds()
    {
        Assert.Equal(DeviceKinds.FanHub, NavKeys.KindOf(NavKeys.ForKind(DeviceKinds.FanHub)));
        Assert.Null(NavKeys.KindOf(NavKeys.Settings));
    }
}
