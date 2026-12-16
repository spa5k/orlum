// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Diagnostics;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Windows.UI.ViewManagement;

namespace Orlum.App.Services;

/// <summary>
/// The 30 fps light-preview clock (design D7, D11; task 2.4). One instance per preview host (a page or a control):
/// <code>
/// _timer = new PreviewTimer(this, t => { _frame.Render(zones, source, brightness, t); Art.RefreshPreview(); });
/// _timer.IsAnimated = EffectPreview.IsSourceAnimated(device.Source); // whenever the source changes
/// _timer.Invalidate();                                                // draw a still frame now
/// </code>
/// The timer runs only while <see cref="EffectPreview.ShouldAnimate"/> holds: the main window is visible
/// (<see cref="App.IsWindowVisible"/>), the host is loaded (its page is the current page), Windows "Animation
/// effects" is on, and <see cref="IsAnimated"/> is true. Otherwise it is stopped and the host shows a still frame
/// (rendered once on every <see cref="Invalidate"/> and whenever the conditions change). Dispose it with the host
/// (it also detaches itself when the host unloads and re-attaches when it loads again).
/// </summary>
public sealed class PreviewTimer : IDisposable
{
    private static readonly UISettings Ui = new();
    private static readonly Stopwatch Clock = Stopwatch.StartNew();
    private static bool _animationsEnabled = Ui.AnimationsEnabled;
    private static event EventHandler? AnimationsEnabledChanged;

    private readonly FrameworkElement _host;
    private readonly Action<double> _render;
    private readonly DispatcherQueueTimer _timer;
    private bool _isLoaded;
    private bool _isAnimated;
    private bool _disposed;

    static PreviewTimer()
    {
        // Raised on a background thread; hop to each timer's dispatcher in OnAnimationsSettingChanged.
        Ui.AnimationsEnabledChanged += (_, _) =>
        {
            _animationsEnabled = Ui.AnimationsEnabled;
            AnimationsEnabledChanged?.Invoke(null, EventArgs.Empty);
        };
    }

    /// <param name="host">The element showing the preview; the timer runs only while it is loaded.</param>
    /// <param name="renderFrame">Draws one frame for the given time in seconds (monotonic, shared by all previews).</param>
    public PreviewTimer(FrameworkElement host, Action<double> renderFrame)
    {
        _host = host;
        _render = renderFrame;
        _timer = host.DispatcherQueue.CreateTimer();
        _timer.Interval = EffectPreview.FrameInterval;
        _timer.IsRepeating = true;
        _timer.Tick += (_, _) => RenderNow();
        host.Loaded += OnLoaded;
        host.Unloaded += OnUnloaded;
        if (host.IsLoaded)
        {
            Attach();
        }
    }

    /// <summary>True when Windows "Animation effects" is on (false = reduced motion: still frames only).</summary>
    public static bool AnimationsEnabled => _animationsEnabled;

    /// <summary>Seconds on the shared preview clock (use it for still frames so every preview agrees).</summary>
    public static double Now => Clock.Elapsed.TotalSeconds;

    /// <summary>Whether the previewed source changes over time. Set it whenever the source changes.</summary>
    public bool IsAnimated
    {
        get => _isAnimated;
        set
        {
            if (_isAnimated != value)
            {
                _isAnimated = value;
                Update();
            }
        }
    }

    /// <summary>True while frames are being produced at 30 fps.</summary>
    public bool IsRunning => _timer.IsRunning;

    /// <summary>Render one frame now (call after the previewed state changed).</summary>
    public void Invalidate()
    {
        if (!_disposed)
        {
            RenderNow();
        }
    }

    private void RenderNow() => _render(Now);

    private void OnLoaded(object sender, RoutedEventArgs e) => Attach();

    private void OnUnloaded(object sender, RoutedEventArgs e) => Detach();

    // App-wide events are only held while the host is loaded, so an unloaded page is never kept alive by them.
    private void Attach()
    {
        if (_isLoaded || _disposed)
        {
            return;
        }
        _isLoaded = true;
        App.WindowVisibilityChanged += OnConditionsChanged;
        AnimationsEnabledChanged += OnAnimationsSettingChanged;
        Update();
    }

    private void Detach()
    {
        if (!_isLoaded)
        {
            return;
        }
        _isLoaded = false;
        App.WindowVisibilityChanged -= OnConditionsChanged;
        AnimationsEnabledChanged -= OnAnimationsSettingChanged;
        Update();
    }

    private void OnConditionsChanged(object? sender, EventArgs e) => Update();

    private void OnAnimationsSettingChanged(object? sender, EventArgs e) => _host.DispatcherQueue.TryEnqueue(Update);

    private void Update()
    {
        if (_disposed)
        {
            return;
        }
        var run = EffectPreview.ShouldAnimate(App.IsWindowVisible, _isLoaded, !_animationsEnabled, _isAnimated);
        if (run && !_timer.IsRunning)
        {
            _timer.Start();
        }
        else if (!run && _timer.IsRunning)
        {
            _timer.Stop();
        }
        if (_isLoaded)
        {
            RenderNow(); // a still frame, or the first frame of the animation
        }
    }

    public void Dispose()
    {
        if (_disposed)
        {
            return;
        }
        Detach();
        _disposed = true;
        _timer.Stop();
        _host.Loaded -= OnLoaded;
        _host.Unloaded -= OnUnloaded;
    }
}
