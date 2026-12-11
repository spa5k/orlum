// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using CommunityToolkit.Mvvm.ComponentModel;
using Lightsmith.Client;
using Microsoft.UI.Dispatching;

namespace Lightsmith.App.Services;

/// <summary>
/// Owns the single <see cref="LightsmithClient"/> of the app (design D3): connect → trust check → hello →
/// subscribe, reconnect with backoff (1 s → 10 s). All properties change and all events fire on the UI
/// thread, so pages can bind to it directly. Available as <see cref="App.Connection"/>.
/// </summary>
public sealed partial class ConnectionService : ObservableObject
{
    private static readonly TimeSpan MinBackoff = TimeSpan.FromSeconds(1);
    private static readonly TimeSpan MaxBackoff = TimeSpan.FromSeconds(10);

    private readonly DispatcherQueue _dispatcher;
    private readonly CancellationTokenSource _stop = new();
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
    public LightsmithClient? Client { get; private set; }

    /// <summary>Test instance from <c>LIGHTSMITH_INSTANCE</c> (null = the installed service).</summary>
    public string? Instance { get; }

    /// <summary>True between a successful hello+subscribe and the loss of the connection.</summary>
    [ObservableProperty]
    public partial bool IsConnected { get; private set; }

    /// <summary>True while a connection attempt is in progress.</summary>
    [ObservableProperty]
    public partial bool IsConnecting { get; private set; }

    /// <summary>Why the last attempt failed or the connection was lost (null when none yet).</summary>
    [ObservableProperty]
    public partial LightsmithException? LastError { get; private set; }

    /// <summary>Delay before the next automatic attempt (shown on the Disconnected page).</summary>
    [ObservableProperty]
    public partial TimeSpan RetryDelay { get; private set; }

    /// <summary><c>daemon.hello</c> result of the current connection.</summary>
    [ObservableProperty]
    public partial HelloResult? Hello { get; private set; }

    /// <summary>Raised on the UI thread after hello + subscribe succeeded.</summary>
    public event EventHandler? Connected;

    /// <summary>Raised on the UI thread when an established connection is lost.</summary>
    public event EventHandler<LightsmithException>? Disconnected;

    /// <summary>Server notifications, raised on the UI thread (unknown ones are already filtered out).</summary>
    public event EventHandler<LightsmithNotification>? NotificationReceived;

    /// <summary>
    /// The connected client, or throws <see cref="LightsmithException"/> <c>daemon_unavailable</c>. Use it in page
    /// commands: <c>await App.Connection.RequireClient().SetColorAsync(...)</c>.
    /// </summary>
    public LightsmithClient RequireClient() =>
        Client is { IsConnected: true } c
            ? c
            : throw new LightsmithException(ErrorCodes.DaemonUnavailable, "not connected to the Lightsmith service",
                hint: "wait for the connection to come back, or press Retry");

    /// <summary>Start the connect/reconnect loop (idempotent).</summary>
    public void Start() => _loop ??= Task.Run(RunAsync);

    /// <summary>Skip the current backoff delay and try to connect now.</summary>
    public void RetryNow() => _wake.TrySetResult();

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
            LightsmithClient? client = null;
            var lost = new TaskCompletionSource<LightsmithException>(TaskCreationOptions.RunContinuationsAsynchronously);
            try
            {
                client = await LightsmithClient.ConnectAsync(new LightsmithClientOptions { Instance = Instance }, ct);
                client.Disconnected += (_, e) => lost.TrySetResult(e);
                client.NotificationReceived += (s, n) => OnUi(() =>
                {
                    if (ReferenceEquals(s, Client))
                    {
                        NotificationReceived?.Invoke(this, n);
                    }
                });
                await client.SubscribeAsync(ct: ct);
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
            catch (LightsmithException e)
            {
                OnUi(() => LastError = e);
            }
            catch (Exception e)
            {
                OnUi(() => LastError = new LightsmithException(ErrorCodes.DaemonUnavailable, e.Message, inner: e));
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

    private static TaskCompletionSource NewSignal() => new(TaskCreationOptions.RunContinuationsAsynchronously);
}
