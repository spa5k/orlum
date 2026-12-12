// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using CommunityToolkit.Mvvm.ComponentModel;
using Lightsmith.Client;

namespace Lightsmith.App.Services;

/// <summary>
/// Tracks the capabilities advertised by the connected daemon in <c>daemon.hello</c> (design D12, task 3.4).
/// Feature-gated code queries this service (or calls <see cref="Require"/>) so that no phase 2 IPC method is
/// ever sent to an older daemon that did not announce it.
/// </summary>
public sealed partial class CapabilityService : ObservableObject, IDisposable
{
    private readonly ConnectionService? _connection;
    private HashSet<string> _capabilities = new(StringComparer.Ordinal);
    private bool _disposed;

    /// <summary>Create a capability service that follows <paramref name="connection"/> across connects and disconnects.</summary>
    public CapabilityService(ConnectionService connection)
    {
        ArgumentNullException.ThrowIfNull(connection);
        _connection = connection;
        _connection.Connected += OnConnected;
        _connection.Disconnected += OnDisconnected;
        if (_connection.IsConnected)
        {
            Update(_connection.Hello?.Capabilities);
        }
    }

    /// <summary>Create a standalone capability service from an explicit capability list (e.g. for offline logic or snapshots).</summary>
    public CapabilityService(IEnumerable<string>? capabilities = null)
    {
        Update(capabilities);
    }

    /// <summary>All capability names announced by the current daemon.</summary>
    public IReadOnlySet<string> All => _capabilities;

    /// <summary>True when the daemon announced <see cref="Capabilities.ZoneResize"/> (<c>devices.resize_zone</c>).</summary>
    [ObservableProperty]
    public partial bool HasZoneResize { get; private set; }

    /// <summary>True when the daemon announced <see cref="Capabilities.SceneMeta"/> (<c>profiles.set_meta</c>, scene previews).</summary>
    [ObservableProperty]
    public partial bool HasSceneMeta { get; private set; }

    /// <summary>True when the daemon announced <see cref="Capabilities.Properties"/> (<c>properties.*</c>, <c>property.changed</c>).</summary>
    [ObservableProperty]
    public partial bool HasProperties { get; private set; }

    /// <summary>Raised whenever the active capability set changes (on connect, disconnect, or manual <see cref="Update"/>).</summary>
    public event EventHandler? Changed;

    /// <summary>Whether the daemon announced <paramref name="capability"/>.</summary>
    public bool Has(string capability) => _capabilities.Contains(capability);

    /// <summary>
    /// Throw a local <see cref="LightsmithException"/> (<c>unsupported</c>) if <paramref name="capability"/> is
    /// missing, preventing any unsupported IPC call from being sent over the pipe.
    /// </summary>
    public void Require(string capability, string? featureName = null)
    {
        if (Has(capability))
        {
            return;
        }
        var label = string.IsNullOrWhiteSpace(featureName) ? capability : featureName;
        throw new LightsmithException(
            ErrorCodes.Unsupported,
            $"the running Lightsmith service does not support {label}",
            hint: "Update the Lightsmith service to use this feature.");
    }

    /// <summary>Guard before calling <c>properties.get</c> or <c>properties.set</c>.</summary>
    public void RequireProperties() => Require(Capabilities.Properties, "device settings and readings");

    /// <summary>Guard before calling <c>profiles.set_meta</c>.</summary>
    public void RequireSceneMeta() => Require(Capabilities.SceneMeta, "scene names, icons and order");

    /// <summary>Guard before showing or calling zone resize features.</summary>
    public void RequireZoneResize() => Require(Capabilities.ZoneResize, "zone resizing");

    /// <summary>Replace the active capability set (null or empty clears all capabilities).</summary>
    public void Update(IEnumerable<string>? capabilities)
    {
        var next = capabilities is null
            ? new HashSet<string>(StringComparer.Ordinal)
            : new HashSet<string>(capabilities, StringComparer.Ordinal);
        if (_capabilities.SetEquals(next))
        {
            return;
        }
        _capabilities = next;
        HasZoneResize = next.Contains(Capabilities.ZoneResize);
        HasSceneMeta = next.Contains(Capabilities.SceneMeta);
        HasProperties = next.Contains(Capabilities.Properties);
        Changed?.Invoke(this, EventArgs.Empty);
    }

    private void OnConnected(object? sender, EventArgs e) => Update(_connection?.Hello?.Capabilities);

    private void OnDisconnected(object? sender, LightsmithException e) => Update(null);

    public void Dispose()
    {
        if (_disposed)
        {
            return;
        }
        _disposed = true;
        if (_connection is not null)
        {
            _connection.Connected -= OnConnected;
            _connection.Disconnected -= OnDisconnected;
        }
    }
}
