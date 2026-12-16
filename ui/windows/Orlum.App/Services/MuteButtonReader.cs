// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Windows.Devices.Enumeration;
using Windows.Devices.HumanInterfaceDevice;

namespace Orlum.App.Services;

/// <summary>
/// Listens for the mute button of one microphone (<see cref="MuteButton"/>) until it is disposed. It only reads what the
/// microphone sends by itself; nothing is sent to it.
/// </summary>
internal sealed class MuteButtonReader : IDisposable
{
    private static readonly TimeSpan Retry = TimeSpan.FromSeconds(5);

    private readonly CancellationTokenSource _stop = new();
    private readonly string _selector;
    private readonly Action _changed;

    /// <param name="usbId"><c>vid:pid</c> of the microphone.</param>
    /// <param name="container">The physical device, for two microphones of the same model.</param>
    /// <param name="changed">Called on a thread-pool thread when <see cref="Muted"/> changed.</param>
    public MuteButtonReader(string usbId, Guid container, Action changed)
    {
        _changed = changed;
        var vid = Convert.ToUInt16(usbId[..4], 16);
        var pid = Convert.ToUInt16(usbId[5..], 16);
        // Consumer control: the collection that has the button.
        _selector = $"{HidDevice.GetDeviceSelector(0x000C, 0x0001, vid, pid)} AND System.Devices.ContainerId:=\"{container:B}\"";
        Task.Run(() => RunAsync(_stop.Token)).SafeFireAndForget("Listening for a microphone's mute button");
    }

    /// <summary>Whether the button muted the microphone; null while that isn't known.</summary>
    public bool? Muted { get; private set; }

    private async Task RunAsync(CancellationToken ct)
    {
        while (!ct.IsCancellationRequested)
        {
            try
            {
                if (await DeviceInformation.FindAllAsync(_selector) is [var device, ..])
                {
                    await ListenAsync(device.Id, ct);
                }
            }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
            {
                // Unplugged, or the PC slept: what the button did meanwhile isn't known.
                Set(null);
            }
            await Task.Delay(Retry, ct);
        }
    }

    private async Task ListenAsync(string path, CancellationToken ct)
    {
        using var handle = File.OpenHandle(path, FileMode.Open, FileAccess.Read, FileShare.ReadWrite, FileOptions.Asynchronous);
        using var stream = new FileStream(handle, FileAccess.Read, bufferSize: 0, isAsync: true);
        var report = new byte[256];
        while (await stream.ReadAsync(report, ct) is > 0 and var length)
        {
            if (MuteButton.Read(report.AsSpan(0, length)) is { } muted)
            {
                Set(muted);
            }
        }
    }

    private void Set(bool? muted)
    {
        if (Muted != muted)
        {
            Muted = muted;
            _changed();
        }
    }

    public void Dispose()
    {
        _stop.Cancel();
        _stop.Dispose();
    }
}
