// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Diagnostics;

namespace Orlum.App.Services;

/// <summary>
/// Latest-wins rate throttle (design D5): ensures at most one async send is in flight at a time,
/// enforces a minimum interval between sends (e.g. 50 ms), drops intermediate values while busy or
/// waiting, and always delivers the final value. Intended for UI-thread callers.
/// </summary>
public sealed class LatestWinsThrottle<T> : IDisposable
{
    private readonly TimeSpan _interval;
    private readonly Func<T, CancellationToken, Task> _sendAsync;
    private readonly Action<Exception>? _onError;
    private CancellationTokenSource _cts = new();

    private T? _latest;
    private bool _hasPending;
    private bool _running;
    private long _lastSentTimestamp;
    private bool _hasSentOnce;
    private bool _disposed;

    public LatestWinsThrottle(TimeSpan interval, Func<T, CancellationToken, Task> sendAsync, Action<Exception>? onError = null)
    {
        _interval = interval;
        _sendAsync = sendAsync;
        _onError = onError;
    }

    /// <summary>True while a send is in flight or a pending value is scheduled to be sent.</summary>
    public bool IsActive => _running || _hasPending;

    /// <summary>Queue <paramref name="value"/> as the latest value to send.</summary>
    public void Post(T value)
    {
        if (_disposed)
        {
            return;
        }
        _latest = value;
        _hasPending = true;
        if (!_running)
        {
            _running = true;
            PumpAsync().SafeFireAndForget("Pump");
        }
    }

    /// <summary>Drop any unsent value and cancel the current wait/send without disposing the throttle.</summary>
    public void CancelPending()
    {
        _hasPending = false;
        _latest = default;
        if (!_disposed)
        {
            _cts.Cancel();
            _cts.Dispose();
            _cts = new CancellationTokenSource();
        }
    }

    private async Task PumpAsync()
    {
        try
        {
            while (_hasPending && !_disposed)
            {
                var token = _cts.Token;
                if (_hasSentOnce)
                {
                    var elapsed = Stopwatch.GetElapsedTime(_lastSentTimestamp);
                    var remaining = _interval - elapsed;
                    if (remaining > TimeSpan.Zero)
                    {
                        try
                        {
                            await Task.Delay(remaining, token);
                        }
                        catch (OperationCanceledException)
                        {
                            if (_disposed || !_hasPending)
                            {
                                break;
                            }
                            continue;
                        }
                    }
                }

                if (!_hasPending || _disposed)
                {
                    break;
                }

                var value = _latest!;
                _hasPending = false;
                _latest = default;
                _lastSentTimestamp = Stopwatch.GetTimestamp();
                _hasSentOnce = true;

                try
                {
                    await _sendAsync(value, _cts.Token);
                }
                catch (OperationCanceledException)
                {
                    // Cancelled by CancelPending or Dispose.
                }
                catch (Exception ex)
                {
                    _onError?.Invoke(ex);
                }
            }
        }
        finally
        {
            _running = false;
            if (_hasPending && !_disposed)
            {
                _running = true;
                PumpAsync().SafeFireAndForget("Pump");
            }
        }
    }

    public void Dispose()
    {
        if (_disposed)
        {
            return;
        }
        _disposed = true;
        _hasPending = false;
        _latest = default;
        _cts.Cancel();
        _cts.Dispose();
    }
}
