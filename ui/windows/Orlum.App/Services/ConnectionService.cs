// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using CommunityToolkit.Mvvm.ComponentModel;
using Orlum.Client;
using Microsoft.UI.Dispatching;

namespace Orlum.App.Services;

/// <summary>
/// Owns the single <see cref="OrlumClient"/> of the app (design D3): connect → trust check → hello →
/// subscribe, reconnect with backoff (1 s → 10 s). All properties change and all events fire on the UI
/// thread, so pages can bind to it directly. Available as <see cref="App.Connection"/>.
/// </summary>
[System.Diagnostics.CodeAnalysis.SuppressMessage("Design", "CA1001", Justification = "App-lifetime singleton: StopAsync cancels _stop at exit, and the reconnect loop may still observe its token afterwards, so it is never disposed.")]
public sealed partial class ConnectionService : ObservableObject
{
    private static readonly TimeSpan MinBackoff = TimeSpan.FromSeconds(1);
    private static readonly TimeSpan MaxBackoff = TimeSpan.FromSeconds(10);

    private readonly DispatcherQueue _dispatcher;
    private readonly CancellationTokenSource _stop = new();
    private readonly object _subscriptionLock = new();
    private string[]? _desiredEvents;
    private TaskCompletionSource _wake = NewSignal();
    private Task? _loop;

    public ConnectionService(DispatcherQueue dispatcher)
    {
        _dispatcher = dispatcher;
        // Validated by ConnectAsync, so an invalid value shows up as a usage error instead of silently
        // connecting to the service.
        Instance = Environment.GetEnvironmentVariable(PipeName.InstanceEnv) is { Length: > 0 } v ? v : null;
    }

    /// <summary>The connected client, or null while disconnected. Prefer <see cref="RequireClient"/>.</summary>
    public OrlumClient? Client { get; private set; }

    /// <summary>Test instance from <c>ORLUM_INSTANCE</c> (null = the installed service).</summary>
    public string? Instance { get; }

    /// <summary>True between a successful hello+subscribe and the loss of the connection.</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasZoneResize), nameof(HasProfileMeta), nameof(HasProperties))]
    public partial bool IsConnected { get; private set; }

    /// <summary>True while a connection attempt is in progress.</summary>
    [ObservableProperty]
    public partial bool IsConnecting { get; private set; }

    /// <summary>Why the last attempt failed or the connection was lost (null when none yet).</summary>
    [ObservableProperty]
    public partial OrlumException? LastError { get; private set; }

    /// <summary>Delay before the next automatic attempt (shown on the Disconnected page).</summary>
    [ObservableProperty]
    public partial TimeSpan RetryDelay { get; private set; }

    /// <summary><c>daemon.hello</c> result of the current connection.</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasZoneResize), nameof(HasProfileMeta), nameof(HasProperties))]
    public partial HelloResult? Hello { get; private set; }

    /// <summary>Whether the connected daemon announced <paramref name="capability"/> in <c>daemon.hello</c>.</summary>
    public bool HasCapability(string capability) =>
        IsConnected && (Hello?.Capabilities.Contains(capability) ?? false);

    /// <summary>Whether the connected daemon supports <c>devices.resize_zone</c>.</summary>
    public bool HasZoneResize => HasCapability(Capabilities.ZoneResize);

    /// <summary>Whether the connected daemon supports profile metadata (<c>profiles.set_meta</c>).</summary>
    public bool HasProfileMeta => HasCapability(Capabilities.ProfileMeta);

    /// <summary>Whether the connected daemon supports device properties (<c>properties.*</c>).</summary>
    public bool HasProperties => HasCapability(Capabilities.Properties);

    /// <summary>Raised on the UI thread after hello + subscribe succeeded.</summary>
    public event EventHandler? Connected;

    /// <summary>Raised on the UI thread when an established connection is lost.</summary>
    public event EventHandler<OrlumException>? Disconnected;

    /// <summary>Server notifications, raised on the UI thread (unknown ones are already filtered out).</summary>
    public event EventHandler<OrlumNotification>? NotificationReceived;

    /// <summary>
    /// The connected client, or throws <see cref="OrlumException"/> <c>daemon_unavailable</c>. Use it in page
    /// commands: <c>await App.Connection.RequireClient().SetColorAsync(...)</c>.
    /// </summary>
    public OrlumClient RequireClient() =>
        Client is { IsConnected: true } c
            ? c
            : throw new OrlumException(ErrorCodes.DaemonUnavailable, "not connected to the Orlum service",
                hint: "wait for the connection to come back, or press Retry");

    /// <summary>Start the connect/reconnect loop (idempotent).</summary>
    public void Start() => _loop ??= Task.Run(RunAsync);

    /// <summary>Skip the current backoff delay and try to connect now.</summary>
    public void RetryNow() => _wake.TrySetResult();

    /// <summary>
    /// Replace the active <c>events.subscribe</c> event list on the current connection and remember it for
    /// future reconnects (design D8). Pass <c>null</c> for the daemon's default (non-volatile) event list.
    /// Automatically omits <see cref="EventNames.PropertyChanged"/> if the connected daemon does not
    /// advertise the <c>properties</c> capability.
    /// </summary>
    public async Task<SubscribeResult?> SetSubscriptionAsync(IEnumerable<string>? events, CancellationToken ct = default)
    {
        var snapshot = events?.ToArray();
        lock (_subscriptionLock)
        {
            _desiredEvents = snapshot;
        }
        if (Client is not { IsConnected: true } client)
        {
            return null;
        }
        return await client.SubscribeAsync(EffectiveEventsFor(client, snapshot), ct).ConfigureAwait(false);
    }

    /// <summary>Stop reconnecting and close the connection.</summary>
    public async Task StopAsync()
    {
        _stop.Cancel();
        RetryNow();
        if (Client is { } c)
        {
            await c.DisposeAsync();
        }
        if (_loop is not null)
        {
            try
            {
                await _loop.WaitAsync(TimeSpan.FromSeconds(2));
            }
            catch
            {
                // shutting down
            }
        }
    }

    private async Task RunAsync()
    {
        var backoff = MinBackoff;
        var ct = _stop.Token;
        while (!ct.IsCancellationRequested)
        {
            _wake = NewSignal();
            OnUi(() => IsConnecting = true);
            OrlumClient? client = null;
            var lost = new TaskCompletionSource<OrlumException>(TaskCreationOptions.RunContinuationsAsynchronously);
            try
            {
                client = await OrlumClient.ConnectAsync(new OrlumClientOptions { Instance = Instance }, ct);
                client.Disconnected += (_, e) => lost.TrySetResult(e);
                client.NotificationReceived += (s, n) => OnUi(() =>
                {
                    if (ReferenceEquals(s, Client))
                    {
                        NotificationReceived?.Invoke(this, n);
                    }
                });
                string[]? desired;
                lock (_subscriptionLock)
                {
                    desired = _desiredEvents;
                }
                await client.SubscribeAsync(EffectiveEventsFor(client, desired), ct);
                backoff = MinBackoff;
                var connected = client;
                OnUi(() =>
                {
                    Client = connected;
                    Hello = connected.Hello;
                    LastError = null;
                    IsConnecting = false;
                    IsConnected = true;
                    Connected?.Invoke(this, EventArgs.Empty);
                });

                var why = await lost.Task.WaitAsync(ct);
                OnUi(() =>
                {
                    Client = null;
                    LastError = why;
                    IsConnected = false;
                    Disconnected?.Invoke(this, why);
                });
                // A lost connection usually means a restart: retry quickly.
                await DelayAsync(MinBackoff, ct);
                continue;
            }
            catch (OperationCanceledException) when (ct.IsCancellationRequested)
            {
                break;
            }
            catch (OrlumException e)
            {
                OnUi(() => LastError = e);
            }
            catch (Exception e)
            {
                OnUi(() => LastError = new OrlumException(ErrorCodes.DaemonUnavailable, e.Message, inner: e));
            }
            finally
            {
                // Every way out of the try means this client is dead (failed, lost or stopping).
                client?.Dispose();
            }

            var delay = backoff;
            backoff = TimeSpan.FromTicks(Math.Min(backoff.Ticks * 2, MaxBackoff.Ticks));
            OnUi(() =>
            {
                Client = null;
                IsConnected = false;
                IsConnecting = false;
                RetryDelay = delay;
            });
            await DelayAsync(delay, ct);
        }
        OnUi(() =>
        {
            IsConnecting = false;
            IsConnected = false;
        });
    }

    private async Task DelayAsync(TimeSpan delay, CancellationToken ct)
    {
        try
        {
            await Task.WhenAny(Task.Delay(delay, ct), _wake.Task);
        }
        catch (OperationCanceledException)
        {
            // stopping
        }
    }

    private void OnUi(Action action)
    {
        if (_dispatcher.HasThreadAccess)
        {
            action();
        }
        else
        {
            _dispatcher.TryEnqueue(() => action());
        }
    }

    private static IEnumerable<string>? EffectiveEventsFor(OrlumClient client, string[]? desired)
    {
        if (desired is null)
        {
            return null;
        }
        if (!client.HasCapability(Capabilities.Properties))
        {
            return desired.Where(e => !string.Equals(e, EventNames.PropertyChanged, StringComparison.Ordinal)).ToArray();
        }
        return desired;
    }

    private static TaskCompletionSource NewSignal() => new(TaskCreationOptions.RunContinuationsAsynchronously);
}
