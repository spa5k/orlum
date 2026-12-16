// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Services;
using Orlum.Client;

namespace Orlum.App.Tests.Core;

public sealed class WindowsMicrophoneListTests
{
    private const uint Microphone = 4;
    private static readonly Guid Container = new("ca48796a-f8a9-11f1-89d9-c4137505090e");

    private static readonly WindowsMicrophone Seiren = new("{0.0.1.00000000}.{f7047368}",
        "Microphone (2- Razer Seiren V3 Mini)", @"{1}.USB\VID_1532&PID_056A&MI_00\B&30EE92D3&0&0000", Microphone, Container);

    [Fact]
    public void Build_UsbMicrophone_IsADeviceWithMuteAndVolume()
    {
        var (endpoint, device) = Assert.Single(WindowsMicrophoneList.Build([Seiren], ["hid:093a:522c:3668e5fe1b70", "os:0000:0000:host"]));

        Assert.Equal(Seiren.EndpointId, endpoint);
        Assert.Equal("hid:1532:056a:ca48796a-f8a9-11f1-89d9-c4137505090e", device.Id);
        Assert.Equal("Razer Seiren V3 Mini", device.Name);
        Assert.Equal(DeviceKinds.Microphone, device.Kind);
        Assert.Equal([PropertyIds.MicMute, PropertyIds.MicGain, MuteButton.PropertyId], device.Properties.Select(p => p.Id));
        Assert.Equal([true, true, false], device.Properties.Select(p => p.IsWritable));
        Assert.Equal(DevicePageMode.Controls, DeviceSectionPlanner.Plan(device).Mode);
    }

    [Fact]
    public void Build_OtherModel_HasNoMuteButton()
    {
        var other = Seiren with { HardwareId = @"{1}.USB\VID_0D8C&PID_0014&MI_00\7&1&0&0000" };

        var (_, device) = Assert.Single(WindowsMicrophoneList.Build([other], []));

        Assert.Equal([PropertyIds.MicMute, PropertyIds.MicGain], device.Properties.Select(p => p.Id));
    }

    [Fact]
    public void MuteButton_ReadsOnlyItsOwnReport()
    {
        Assert.True(MuteButton.Read([0x05, 0x11, 0x01, 0x00]));
        Assert.False(MuteButton.Read([0x05, 0x11, 0x00, 0x00]));
        Assert.Null(MuteButton.Read([0x05, 0x12, 0x01, 0x00]));
        Assert.Null(MuteButton.Read([0x01, 0x11, 0x01]));
        Assert.Null(MuteButton.Read([0x05]));
    }

    [Theory]
    [InlineData(false, true, false, "On. Apps")]
    [InlineData(false, true, true, "Muted on the microphone itself.")]
    [InlineData(true, true, true, "Muted in Windows and")]
    [InlineData(true, true, false, "Muted. Nobody")]
    [InlineData(false, true, null, "On in Windows.")]
    [InlineData(false, false, null, "On in Windows.")]
    public void SwitchWords_SayHeardOnlyWhenKnown(bool muted, bool hasButton, bool? button, string start) =>
        Assert.StartsWith(start, SoundWording.SwitchWords(muted, hasButton, button), StringComparison.Ordinal);

    [Fact]
    public void Build_LeavesOutWhatIsNoPluggedInMicrophone()
    {
        WindowsMicrophone[] others =
        [
            Seiren with { FormFactor = 10 }, // "Stereo Mix"
            Seiren with { FormFactor = 2 }, // line in
            Seiren with { Container = new("00000000-0000-0000-ffff-ffffffffffff") }, // the motherboard's jack
            Seiren with { HardwareId = @"{1}.ROOT\MEDIA\0001" }, // a voice changer
            Seiren with { HardwareId = null },
        ];

        Assert.Empty(WindowsMicrophoneList.Build(others, []));
    }

    [Fact]
    public void Build_LeavesOutTheMicrophoneOfAListedDevice() =>
        Assert.Empty(WindowsMicrophoneList.Build([Seiren], ["hid:1532:056A:00000001"]));

    [Fact]
    public void Build_SeveralMicrophonesOfOneDevice_GetTheirOwnIds()
    {
        var ids = WindowsMicrophoneList.Build([Seiren with { EndpointId = "b" }, Seiren with { EndpointId = "a" }], [])
            .Select(d => (d.EndpointId, d.Device.Id[^2..]));

        Assert.Equal([("a", "0e"), ("b", "#2")], ids);
    }

    [Fact]
    public void Build_SameMicrophones_CompareEqual() =>
        Assert.Equal(WindowsMicrophoneList.Build([Seiren], []), WindowsMicrophoneList.Build([Seiren], []));
}
