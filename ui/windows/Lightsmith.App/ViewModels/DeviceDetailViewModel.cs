// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using CommunityToolkit.Mvvm.ComponentModel;
using Lightsmith.App.Services;

namespace Lightsmith.App.ViewModels;

/// <summary>
/// Device detail page (task 4.2). Stub: <see cref="Load"/> receives the device id passed by
/// <c>App.Navigation.NavigateToDevice(id)</c>; fetch <c>devices.get</c> via
/// <c>App.Connection.RequireClient().GetDeviceAsync(id)</c> for modes and LEDs.
/// </summary>
public sealed partial class DeviceDetailViewModel : ViewModelBase
{
    [ObservableProperty]
    public partial string DeviceId { get; private set; } = "";

    /// <summary>The live store item for <see cref="DeviceId"/> (null if the device is unknown/removed).</summary>
    [ObservableProperty]
    public partial DeviceItem? Device { get; private set; }

    public void Load(string deviceId)
    {
        DeviceId = deviceId;
        Device = Store.FindDevice(deviceId);
    }
}
