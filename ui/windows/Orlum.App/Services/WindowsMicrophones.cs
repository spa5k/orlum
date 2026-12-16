// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Runtime.InteropServices;
using System.Text.Json;
using Microsoft.UI.Dispatching;
using Orlum.Client;

namespace Orlum.App.Services;

/// <summary>
/// USB microphones as devices of the app: on or muted, and their volume, through the volume control of Windows. They
/// follow changes made elsewhere (Windows Settings, another app, the mute button of a <see cref="MuteButton"/> microphone)
/// and being plugged in or out. No microphone is opened: nothing here listens. Lives as long as the app; its members belong
/// to the UI thread, and every Windows call runs on the thread pool.
/// </summary>
public sealed class WindowsMicrophones : ILocalProperties
{
    /// <summary>Marks our own changes in Windows' notifications, so a slider isn't moved while it is dragged.</summary>
    private static readonly Guid Ours = Guid.NewGuid();

    private readonly LightingStore _store;
    private readonly PropertyStore _properties;
    private readonly DispatcherQueue _dispatcher;
    private readonly DispatcherQueueTimer _changed;
    private readonly DeviceWatcher _watcher;
    private CoreAudio.IMMDeviceEnumerator? _enumerator;
    private List<Endpoint> _endpoints = [];
    private Dictionary<string, Endpoint> _byDevice = new(StringComparer.Ordinal);
    private bool _reading;
    private bool _readAgain;

    public WindowsMicrophones(LightingStore store, PropertyStore properties, DispatcherQueue dispatcher)
    {
        _store = store;
        _properties = properties;
        _dispatcher = dispatcher;
        _watcher = new DeviceWatcher(this);
        // Plugging in raises several notifications.
        _changed = dispatcher.CreateTimer();
        _changed.Interval = TimeSpan.FromMilliseconds(300);
        _changed.IsRepeating = false;
        _changed.Tick += (_, _) => ReadAsync().SafeFireAndForget("Reading the microphones");
        _properties.Local = this;
        // The service may list a device (or no longer) that has one of the microphones. Not from inside the event: the
        // list can't change while it reports a change.
        _store.Refreshed += (_, _) => _dispatcher.TryEnqueue(Publish);
        _store.Devices.CollectionChanged += (_, _) => _dispatcher.TryEnqueue(Publish);
    }

    public void Start() => ReadAsync().SafeFireAndForget("Reading the microphones");

    public bool Owns(string deviceId) => _store.IsLocal(deviceId);

    public async Task SetAsync(string deviceId, string propertyId, JsonElement value)
    {
        if (!_byDevice.TryGetValue(deviceId, out var endpoint))
        {
            throw new OrlumException(ErrorCodes.NotFound, "The microphone isn't connected any more.");
        }
        try
        {
            await Task.Run(() => endpoint.Set(propertyId, value));
        }
        catch (Exception ex) when (ex is COMException or InvalidCastException)
        {
            throw new OrlumException(ErrorCodes.DeviceIo, "Windows couldn't change the microphone.",
                hint: "Unplug it and plug it back in, then try again.", inner: ex);
        }
    }

    private async Task ReadAsync()
    {
        if (_reading)
        {
            _readAgain = true;
            return;
        }
        _reading = true;
        try
        {
            do
            {
                _readAgain = false;
                var known = _endpoints;
                _endpoints = await Task.Run(() => Read(known));
                Publish();
            }
            while (_readAgain);
        }
        finally
        {
            _reading = false;
        }
    }

    /// <summary>The microphones Windows has now; the ones in <paramref name="known"/> are kept.</summary>
    private List<Endpoint> Read(List<Endpoint> known)
    {
        if (_enumerator is null)
        {
            var created = CoreAudio.CreateEnumerator();
            created.RegisterEndpointNotificationCallback(_watcher);
            _enumerator = created;
        }
        var list = new List<Endpoint>();
        var devices = _enumerator.EnumAudioEndpoints(CoreAudio.Capture, CoreAudio.Active);
        for (uint i = 0, count = devices.GetCount(); i < count; i++)
        {
            try
            {
                var device = devices.Item(i);
                var id = device.GetId();
                list.Add(known.Find(e => e.About.EndpointId == id) ?? new Endpoint(this, device, id));
            }
            catch (Exception ex) when (ex is COMException or InvalidCastException)
            {
                AppLog.Error("Reading a microphone", ex); // unplugged meanwhile, or a broken sound driver
            }
        }
        foreach (var gone in known.Except(list))
        {
            gone.Dispose();
        }
        return list;
    }

    /// <summary>Bring the app's devices in line with the microphones, and tell their values.</summary>
    private void Publish()
    {
        if (!_store.IsLoaded)
        {
            return;
        }
        var devices = WindowsMicrophoneList.Build(_endpoints.Select(e => e.About),
            _store.Devices.Where(d => !_store.IsLocal(d.Id)).Select(d => d.Id));
        _byDevice = devices.ToDictionary(d => d.Device.Id, d => _endpoints.First(e => e.About.EndpointId == d.EndpointId), StringComparer.Ordinal);
        _store.SetLocalDevices(devices.Select(d => d.Device).ToList());
        foreach (var (id, endpoint) in _byDevice)
        {
            _properties.ApplyLocalValues(id, endpoint.Values());
        }
    }

    private void OnVolumeChanged(Endpoint endpoint) => _dispatcher.TryEnqueue(() =>
    {
        foreach (var (id, _) in _byDevice.Where(d => ReferenceEquals(d.Value, endpoint)))
        {
            _properties.ApplyLocalValues(id, endpoint.Values());
        }
    });

    private void OnDevicesChanged() => _dispatcher.TryEnqueue(_changed.Start);

    /// <summary>One microphone and its volume control.</summary>
    private sealed class Endpoint : CoreAudio.IAudioEndpointVolumeCallback, IDisposable
    {
        private readonly MuteButtonReader? _button;
        private readonly WindowsMicrophones _owner;
        private readonly CoreAudio.IAudioEndpointVolume _volume;
        private volatile float _level;
        private volatile bool _muted;

        public Endpoint(WindowsMicrophones owner, CoreAudio.IMMDevice device, string id)
        {
            _owner = owner;
            var about = device.OpenPropertyStore(0);
            About = new WindowsMicrophone(id,
                CoreAudio.Read(about, CoreAudio.FriendlyName) as string ?? "Microphone",
                CoreAudio.Read(about, CoreAudio.HardwareId) as string,
                CoreAudio.Read(about, CoreAudio.FormFactor) as uint? ?? 0,
                CoreAudio.Read(about, CoreAudio.ContainerId) as Guid? ?? Guid.Empty);
            _volume = (CoreAudio.IAudioEndpointVolume)device.Activate(typeof(CoreAudio.IAudioEndpointVolume).GUID, CoreAudio.AnyContext, 0);
            _level = _volume.GetMasterVolumeLevelScalar();
            _muted = _volume.GetMute();
            _volume.RegisterControlChangeNotify(this);
            if (WindowsMicrophoneList.UsbIdOf(About) is { } usbId && MuteButton.IsReported(usbId))
            {
                _button = new MuteButtonReader(usbId, About.Container, () => _owner.OnVolumeChanged(this));
            }
        }

        public WindowsMicrophone About { get; }

        public Dictionary<string, JsonElement> Values() => new(StringComparer.Ordinal)
        {
            [PropertyIds.MicMute] = JsonSerializer.SerializeToElement(_muted),
            [PropertyIds.MicGain] = JsonSerializer.SerializeToElement(Math.Round(_level * 100.0)),
            [MuteButton.PropertyId] = JsonSerializer.SerializeToElement(_button?.Muted),
        };

        public void Set(string propertyId, JsonElement value)
        {
            switch (propertyId)
            {
                case PropertyIds.MicMute:
                    _volume.SetMute(value.GetBoolean(), Ours);
                    break;
                case PropertyIds.MicGain:
                    _volume.SetMasterVolumeLevelScalar((float)Math.Clamp(value.GetDouble() / 100, 0, 1), Ours);
                    break;
                default:
                    throw new OrlumException(ErrorCodes.Unsupported, "Windows has no such setting for a microphone.");
            }
        }

        /// <summary>The microphone is gone: stop listening for changes.</summary>
        public void Dispose()
        {
            _button?.Dispose();
            try
            {
                _volume.UnregisterControlChangeNotify(this);
            }
            catch (COMException)
            {
                // Windows dropped it with the device.
            }
        }

        public void OnNotify(nint data)
        {
            var change = Marshal.PtrToStructure<CoreAudio.VolumeChange>(data);
            _level = change.Volume;
            _muted = change.Muted != 0;
            if (change.Context != Ours)
            {
                _owner.OnVolumeChanged(this);
            }
        }
    }

    /// <summary>Windows says here that a sound device came, went or was switched off.</summary>
    private sealed class DeviceWatcher(WindowsMicrophones owner) : CoreAudio.IMMNotificationClient
    {
        public void OnDeviceStateChanged(string id, uint state) => owner.OnDevicesChanged();

        public void OnDeviceAdded(string id) => owner.OnDevicesChanged();

        public void OnDeviceRemoved(string id) => owner.OnDevicesChanged();

        public void OnDefaultDeviceChanged(int flow, int role, string? id)
        {
            // Which one is the default doesn't matter here.
        }

        public void OnPropertyValueChanged(string id, CoreAudio.PropertyKey key)
        {
            // Names don't change while the app runs.
        }
    }
}
