// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Collections.Specialized;
using System.Diagnostics;
using Orlum.Client;

namespace Orlum.App.Services;

/// <summary>One timestamped point inside a chart window (<see cref="OffsetSeconds"/> is 0 at the window's start and the window's length at Now).</summary>
public readonly record struct SensorPoint(double OffsetSeconds, double Value);

/// <summary>Snapshot of one sensor's recent readings (60 seconds by default), ready to plot and summarize in plain words.</summary>
public sealed record SensorWindow(
    IReadOnlyList<SensorPoint> Points,
    double? Current,
    double? Min,
    double? Max);

/// <summary>
/// In-memory history (the last <see cref="RetentionSeconds"/>) of numeric sensor and fan readings from <c>system</c> and <c>gpu</c> devices
/// (design D4, task 4.6). Keeps nothing on disk; drops stale history when the connection drops, a device is
/// removed, or the window hides to the tray (when volatile polling stops, design D8). UI thread only.
/// </summary>
public sealed class SensorHistory
{
    /// <summary>Rolling window duration shown on System health charts.</summary>
    public const double WindowSeconds = 60.0;

    /// <summary>How long readings are kept: the longest window a page shows (the graphics card's 10 minutes).</summary>
    public const double RetentionSeconds = 600.0;

    private const double MinSampleSpacingSeconds = 0.1;

    private static readonly Stopwatch Clock = Stopwatch.StartNew();
    private static SensorHistory? _shared;

    private readonly record struct SeriesKey(string DeviceId, string PropertyId);

    private sealed class Series
    {
        public List<(double Time, double Value)> Samples { get; } = [];
        public (double Time, double Value)? CarryOver { get; set; }
    }

    private readonly Dictionary<SeriesKey, Series> _series = [];

    /// <summary>App-wide in-memory history attached to <see cref="App.Properties"/> on first use.</summary>
    public static SensorHistory Shared => _shared ??= CreateShared();

    /// <summary>Monotonic clock in seconds for stamping and querying readings.</summary>
    public static double NowSeconds => Clock.Elapsed.TotalSeconds;

    /// <summary>Whether <paramref name="propertyId"/> is a temperature, load or fan reading shown on System health.</summary>
    public static bool IsHealthReading(string propertyId) =>
        propertyId.StartsWith("temp.", StringComparison.Ordinal)
        || propertyId.StartsWith("load.", StringComparison.Ordinal)
        || IsFanRpm(propertyId)
        || IsFanDuty(propertyId);

    /// <summary>True for <c>fan.&lt;n&gt;.rpm</c>.</summary>
    public static bool IsFanRpm(string propertyId) => TryParseFanIndex(propertyId, ".rpm", out _);

    /// <summary>True for <c>fan.&lt;n&gt;.duty</c>.</summary>
    public static bool IsFanDuty(string propertyId) => TryParseFanIndex(propertyId, ".duty", out _);

    /// <summary>Extract the 1-based fan index from <c>fan.&lt;n&gt;.rpm</c> or <c>fan.&lt;n&gt;.duty</c>.</summary>
    public static bool TryParseFanIndex(string propertyId, string suffix, out int index)
    {
        index = 0;
        if (!propertyId.StartsWith("fan.", StringComparison.Ordinal)
            || !propertyId.EndsWith(suffix, StringComparison.Ordinal))
        {
            return false;
        }
        var middle = propertyId.AsSpan("fan.".Length, propertyId.Length - "fan.".Length - suffix.Length);
        return !middle.IsEmpty && int.TryParse(middle, out index) && index >= 0;
    }

    /// <summary>Record one numeric reading at <paramref name="nowSeconds"/> (defaults to <see cref="NowSeconds"/>).</summary>
    public void Record(string deviceId, string propertyId, double value, double? nowSeconds = null)
    {
        if (double.IsNaN(value) || double.IsInfinity(value))
        {
            return;
        }
        var now = nowSeconds ?? NowSeconds;
        var key = new SeriesKey(deviceId, propertyId);
        if (!_series.TryGetValue(key, out var s))
        {
            s = new Series();
            _series[key] = s;
        }
        if (s.Samples.Count > 0 && now - s.Samples[^1].Time < MinSampleSpacingSeconds)
        {
            s.Samples[^1] = (now, value);
        }
        else
        {
            s.Samples.Add((now, value));
        }
        Prune(s, now);
    }

    /// <summary>
    /// Return the last <paramref name="windowSeconds"/> (default 60) of samples for (<paramref name="deviceId"/>, <paramref name="propertyId"/>),
    /// extending steady readings horizontally up to <c>Now</c> (because the daemon only emits
    /// <c>property.changed</c> when a value changes).
    /// </summary>
    public SensorWindow GetWindow(string deviceId, string propertyId, double? nowSeconds = null, double? liveValue = null,
        double windowSeconds = WindowSeconds)
    {
        var now = nowSeconds ?? NowSeconds;
        windowSeconds = Math.Clamp(windowSeconds, 1.0, RetentionSeconds);
        var start = now - windowSeconds;
        var key = new SeriesKey(deviceId, propertyId);
        var points = new List<SensorPoint>();
        double? current = null;

        if (_series.TryGetValue(key, out var s))
        {
            Prune(s, now);
            // The last reading before the window starts holds until the first one inside it.
            var carry = s.CarryOver;
            foreach (var sample in s.Samples)
            {
                if (sample.Time < start)
                {
                    carry = sample;
                }
            }
            if (carry is { } c)
            {
                points.Add(new SensorPoint(0.0, c.Value));
                current = c.Value;
            }
            foreach (var (t, v) in s.Samples)
            {
                if (t < start)
                {
                    continue;
                }
                var offset = Math.Clamp(t - start, 0.0, windowSeconds);
                if (points.Count > 0 && Math.Abs(points[^1].OffsetSeconds - offset) < 0.01)
                {
                    points[^1] = new SensorPoint(offset, v);
                }
                else
                {
                    points.Add(new SensorPoint(offset, v));
                }
                current = v;
            }
        }

        if (liveValue is { } live && !double.IsNaN(live) && !double.IsInfinity(live))
        {
            current = live;
        }

        if (current is { } cur)
        {
            if (points.Count == 0)
            {
                points.Add(new SensorPoint(windowSeconds, cur));
            }
            else if (points[^1].OffsetSeconds < windowSeconds - 0.05)
            {
                points.Add(new SensorPoint(windowSeconds, cur));
            }
        }

        if (points.Count == 0)
        {
            return new SensorWindow([], null, null, null);
        }

        double min = double.PositiveInfinity;
        double max = double.NegativeInfinity;
        foreach (var p in points)
        {
            if (p.Value < min)
            {
                min = p.Value;
            }
            if (p.Value > max)
            {
                max = p.Value;
            }
        }
        return new SensorWindow(points, current, min, max);
    }

    /// <summary>Seed any current numeric readings already in <see cref="App.Properties"/> for <c>system</c> and <c>gpu</c> devices.</summary>
    public void SeedFromStore()
    {
        if (!App.Capabilities.HasProperties)
        {
            return;
        }
        var now = NowSeconds;
        foreach (var dev in App.Store.Devices)
        {
            if (dev.Kind is not (DeviceKinds.System or DeviceKinds.Gpu))
            {
                continue;
            }
            foreach (var entry in App.Properties.GetDeviceEntries(dev.Id))
            {
                if (!IsHealthReading(entry.Id) || entry.NumberValue is not { } v)
                {
                    continue;
                }
                var key = new SeriesKey(dev.Id, entry.Id);
                if (!_series.TryGetValue(key, out var existing) || (existing.Samples.Count == 0 && existing.CarryOver is null))
                {
                    Record(dev.Id, entry.Id, v, now);
                }
            }
        }
    }

    /// <summary>Remove every series owned by <paramref name="deviceId"/>.</summary>
    public void RemoveDevice(string deviceId)
    {
        foreach (var key in _series.Keys.Where(k => string.Equals(k.DeviceId, deviceId, StringComparison.Ordinal)).ToList())
        {
            _series.Remove(key);
        }
    }

    /// <summary>Clear all in-memory samples.</summary>
    public void Clear() => _series.Clear();

    private static void Prune(Series s, double now)
    {
        var cutoff = now - RetentionSeconds;
        var drop = 0;
        while (drop < s.Samples.Count && s.Samples[drop].Time < cutoff)
        {
            s.CarryOver = s.Samples[drop];
            drop++;
        }
        if (drop > 0)
        {
            s.Samples.RemoveRange(0, drop);
        }
    }

    private static SensorHistory CreateShared()
    {
        var history = new SensorHistory();
        App.Properties.ValuesChanged += (_, e) =>
        {
            var dev = App.Store.FindDevice(e.DeviceId);
            if (dev is null || dev.Kind is not (DeviceKinds.System or DeviceKinds.Gpu))
            {
                return;
            }
            var now = NowSeconds;
            foreach (var propId in e.PropertyIds)
            {
                if (!IsHealthReading(propId))
                {
                    continue;
                }
                if (App.Properties.GetEntry(e.DeviceId, propId)?.NumberValue is { } v)
                {
                    history.Record(e.DeviceId, propId, v, now);
                }
            }
        };
        App.Connection.Disconnected += (_, _) => history.Clear();
        App.WindowVisibilityChanged += (_, _) =>
        {
            // When the window hides to the tray, volatile polling stops (design D8); drop pre-hide samples so
            // restoring the window never draws a stale flat line across the unmonitored gap.
            if (!App.IsWindowVisible)
            {
                history.Clear();
            }
        };
        App.Store.Devices.CollectionChanged += (_, e) =>
        {
            if (e.Action == NotifyCollectionChangedAction.Reset)
            {
                var live = App.Store.Devices.Select(d => d.Id).ToHashSet(StringComparer.Ordinal);
                foreach (var devId in history._series.Keys.Select(k => k.DeviceId).Distinct().Where(id => !live.Contains(id)).ToList())
                {
                    history.RemoveDevice(devId);
                }
            }
            else if (e.OldItems is not null)
            {
                foreach (var removed in e.OldItems.OfType<DeviceItem>())
                {
                    history.RemoveDevice(removed.Id);
                }
            }
        };
        return history;
    }
}
