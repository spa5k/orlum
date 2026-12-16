// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Collections.ObjectModel;
using CommunityToolkit.Mvvm.ComponentModel;
using Orlum.Client;

namespace Orlum.App.Services;

/// <summary>
/// App-wide observable model of devices, state, profiles and effects (design D3). Reloads everything on
/// every (re)connect and applies <c>device.*</c>, <c>state.changed</c> and <c>profile.changed</c>
/// notifications. UI thread only. Available as <see cref="App.Store"/>.
/// </summary>
public sealed partial class LightingStore : ObservableObject
{
    private readonly ConnectionService _connection;
    private readonly Generation _refreshes = new();
    private readonly Generation _profileLoads = new();
    private IReadOnlyList<DeviceSummary> _local = [];

    public LightingStore(ConnectionService connection)
    {
        _connection = connection;
        _connection.Connected += (_, _) => RefreshAsync().SafeFireAndForget("Refresh");
        _connection.NotificationReceived += (_, n) => Apply(n);
    }

    /// <summary>
    /// All devices, in <c>devices.list</c> order (added devices are appended), and the ones the app handles itself
    /// (<see cref="SetLocalDevices"/>).
    /// </summary>
    public ObservableCollection<DeviceItem> Devices { get; } = [];

    /// <summary>Saved profiles (<c>profiles.list</c>), refreshed on <c>profile.changed</c>.</summary>
    public ObservableCollection<ProfileSummary> Profiles { get; } = [];

    /// <summary>Available effects (<c>effects.list</c>).</summary>
    public ObservableCollection<EffectInfo> Effects { get; } = [];

    /// <summary>The profiles that come with Orlum, added or not; empty when the service has none.</summary>
    public IReadOnlyList<ReadyMadeProfile> ReadyMadeProfiles { get; private set; } = [];

    /// <summary>Last loaded profile (from <c>state.get</c>); cleared by any later state mutation.</summary>
    [ObservableProperty]
    public partial string? ActiveProfile { get; private set; }

    /// <summary>True while <see cref="RefreshAsync"/> runs.</summary>
    [ObservableProperty]
    public partial bool IsLoading { get; private set; }

    /// <summary>True once a refresh has completed on the current connection.</summary>
    [ObservableProperty]
    public partial bool IsLoaded { get; private set; }

    /// <summary>Error of the last refresh, if any.</summary>
    [ObservableProperty]
    public partial OrlumException? LastError { get; private set; }

    /// <summary>Raised after <see cref="RefreshAsync"/> completed successfully.</summary>
    public event EventHandler? Refreshed;

    /// <summary>Raised when the devices the app handles itself changed.</summary>
    public event EventHandler? LocalDevicesChanged;

    /// <summary>Raised for <c>device.error</c> notifications (e.g. to show an InfoBar).</summary>
    public event EventHandler<DeviceErrorNotification>? DeviceError;

    /// <summary>Find a device item by id (null if unknown).</summary>
    public DeviceItem? FindDevice(string id) => Devices.FirstOrDefault(d => d.Id == id);

    /// <summary>Whether the app handles this device itself: the service doesn't know it.</summary>
    public bool IsLocal(string id) => _local.Any(d => d.Id == id);

    /// <summary>Replace the devices the app handles itself (<see cref="WindowsMicrophones"/>).</summary>
    public void SetLocalDevices(IReadOnlyList<DeviceSummary> devices)
    {
        if (devices.SequenceEqual(_local))
        {
            return;
        }
        var gone = _local.Where(old => devices.All(d => d.Id != old.Id)).ToList();
        _local = devices;
        foreach (var old in gone)
        {
            if (FindDevice(old.Id) is { } item)
            {
                Devices.Remove(item);
            }
        }
        foreach (var d in devices)
        {
            if (FindDevice(d.Id) is { } item)
            {
                item.UpdateSummary(d);
            }
            else
            {
                Devices.Add(new DeviceItem(d));
            }
        }
        LocalDevicesChanged?.Invoke(this, EventArgs.Empty);
    }

    /// <summary>
    /// Reload devices, state, profiles and effects from the daemon. When refreshes overlap (a reconnect while one is
    /// running), only the latest one applies its results.
    /// </summary>
    public async Task RefreshAsync()
    {
        if (_connection.Client is not { IsConnected: true } client)
        {
            return;
        }
        var ticket = _refreshes.Next();
        var profilesTicket = _profileLoads.Next();
        IsLoading = true;
        try
        {
            var devicesTask = client.ListDevicesAsync();
            var stateTask = client.GetStateAsync();
            var profilesTask = client.ListProfilesAsync();
            var effectsTask = client.ListEffectsAsync();
            var readyMadeTask = client.HasCapability(Capabilities.ReadyMadeProfiles)
                ? client.ListReadyMadeProfilesAsync()
                : Task.FromResult<IReadOnlyList<ReadyMadeProfile>>([]);
            await Task.WhenAll(devicesTask, stateTask, profilesTask, effectsTask, readyMadeTask);
            if (!_refreshes.IsCurrent(ticket))
            {
                return; // a newer refresh started meanwhile and applies its own results
            }

            SyncDevices([.. devicesTask.Result, .. _local]);
            ApplyState(stateTask.Result, applyActiveProfile: _profileLoads.IsCurrent(profilesTicket));
            ReadyMadeProfiles = readyMadeTask.Result;
            if (_profileLoads.IsCurrent(profilesTicket))
            {
                Replace(Profiles, profilesTask.Result);
            }
            Replace(Effects, effectsTask.Result);
            LastError = null;
            IsLoaded = true;
            Refreshed?.Invoke(this, EventArgs.Empty);
        }
        catch (OrlumException e)
        {
            if (_refreshes.IsCurrent(ticket))
            {
                LastError = e;
            }
        }
        finally
        {
            if (_refreshes.IsCurrent(ticket))
            {
                IsLoading = false;
            }
        }
    }

    /// <summary>Reload only the profile list and active profile (the latest of overlapping reloads wins).</summary>
    public async Task RefreshProfilesAsync()
    {
        if (_connection.Client is not { IsConnected: true } client)
        {
            return;
        }
        var ticket = _profileLoads.Next();
        try
        {
            var profiles = await client.ListProfilesAsync();
            var state = await client.GetStateAsync();
            if (!_profileLoads.IsCurrent(ticket))
            {
                return;
            }
            Replace(Profiles, profiles);
            ActiveProfile = state.ActiveProfile;
        }
        catch (OrlumException e)
        {
            if (_profileLoads.IsCurrent(ticket))
            {
                LastError = e;
            }
        }
    }

    private void SyncDevices(IReadOnlyList<DeviceSummary> devices)
    {
        var ids = devices.Select(d => d.Id).ToHashSet();
        for (var i = Devices.Count - 1; i >= 0; i--)
        {
            if (!ids.Contains(Devices[i].Id))
            {
                Devices.RemoveAt(i);
            }
        }
        for (var i = 0; i < devices.Count; i++)
        {
            var existing = FindDevice(devices[i].Id);
            if (existing is null)
            {
                Devices.Insert(Math.Min(i, Devices.Count), new DeviceItem(devices[i]));
            }
            else
            {
                existing.UpdateSummary(devices[i]);
                var at = Devices.IndexOf(existing);
                if (at != i && i < Devices.Count)
                {
                    Devices.Move(at, i);
                }
            }
        }
    }

    private void ApplyState(StateGetResult state, bool applyActiveProfile)
    {
        foreach (var s in state.Devices)
        {
            if (FindDevice(s.Id) is { } item)
            {
                item.UpdateSource(s.Source, s.Brightness);
                item.UpdateStatus(s.Status);
            }
        }
        if (applyActiveProfile)
        {
            ActiveProfile = state.ActiveProfile;
        }
    }

    private void Apply(OrlumNotification n)
    {
        switch (n)
        {
            case DeviceAddedNotification a:
                if (FindDevice(a.Device.Id) is { } dup)
                {
                    dup.UpdateSummary(a.Device);
                }
                else
                {
                    AddDevice(a.Device);
                }
                break;
            case DeviceChangedNotification c:
                if (FindDevice(c.Device.Id) is { } changed)
                {
                    changed.UpdateSummary(c.Device);
                }
                else
                {
                    AddDevice(c.Device);
                }
                break;
            case DeviceRemovedNotification r:
                if (FindDevice(r.Id) is { } removed)
                {
                    Devices.Remove(removed);
                }
                break;
            case DeviceErrorNotification e:
                DeviceError?.Invoke(this, e);
                break;
            case StateChangedNotification s:
                FindDevice(s.Id)?.UpdateSource(s.Source, s.Brightness);
                // Any state mutation clears the active profile; profiles.load sets it again and is
                // followed by profile.changed {action: loaded}, which refreshes it below.
                ActiveProfile = null;
                break;
            case ProfileChangedNotification:
                RefreshProfilesAsync().SafeFireAndForget("RefreshProfiles");
                break;
        }
    }

    /// <summary>A device that comes back (plugged in again, switched on) goes on with its lights: ask what they are.</summary>
    private void AddDevice(DeviceSummary device)
    {
        Devices.Add(new DeviceItem(device));
        LoadLightsAsync(device.Id).SafeFireAndForget("Loading a device's lights");
    }

    private async Task LoadLightsAsync(string id)
    {
        if (_connection.Client is not { IsConnected: true } client)
        {
            return;
        }
        try
        {
            var state = await client.GetStateAsync(id);
            foreach (var s in state.Devices)
            {
                FindDevice(s.Id)?.UpdateSource(s.Source, s.Brightness);
            }
        }
        catch (OrlumException)
        {
            // Gone again already.
        }
    }

    private static void Replace<T>(ObservableCollection<T> target, IReadOnlyList<T> items)
    {
        target.Clear();
        foreach (var item in items)
        {
            target.Add(item);
        }
    }
}
