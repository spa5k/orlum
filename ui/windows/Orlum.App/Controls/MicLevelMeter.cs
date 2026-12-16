// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Runtime.InteropServices;
using Orlum.App.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Shapes;
using Windows.Devices.Enumeration;
using Windows.Media;
using Windows.Media.Audio;
using Windows.Media.Capture;
using Windows.Media.Devices;
using Windows.Media.Render;

namespace Orlum.App.Controls;

/// <summary>
/// The control of the "Test my microphone" row: a level meter and a Start test button (and <see cref="Picker"/>, the
/// Windows microphones, for a row of its own). The meter is flat and grey until the user starts a test; the
/// microphone is opened only while the test runs (it stops on Stop test, when the control unloads, or after two
/// minutes). Nothing is recorded or kept. What the test finds is in <see cref="Status"/>, for the row's description.
/// </summary>
public sealed partial class MicLevelMeter : UserControl
{
    private const int Bars = 20;
    private const double BarHeight = 8;
    private static readonly TimeSpan MaxRun = TimeSpan.FromMinutes(2);
    private const string IdleWords = "Press Start test and talk. Nothing is recorded.";

    private readonly List<Rectangle> _bars = [];
    private readonly ComboBox _picker = new() { MinWidth = 200, MaxWidth = 320, Visibility = Visibility.Collapsed };
    private readonly Button _start = new() { Content = "Start test", MinWidth = 120, VerticalAlignment = VerticalAlignment.Center };
    private readonly StackPanel _meter = new() { Orientation = Orientation.Horizontal, Spacing = 2, VerticalAlignment = VerticalAlignment.Center };
    private readonly DispatcherTimer _timer = new() { Interval = TimeSpan.FromMilliseconds(50) };
    private AudioGraph? _graph;
    private AudioFrameOutputNode? _output;
    private DateTime _started;
    private float _peak;     // written on the audio thread, read on the UI thread
    private int _frames;     // audio blocks read since the test started (audio thread)
    private string? _error;  // why reading the audio failed (audio thread)
    private double _shown;   // decays smoothly
    private bool _ran;       // a test ran since the control was made

    public MicLevelMeter()
    {
        IsTabStop = false;
        AutomationProperties.SetAccessibilityView(_meter, Microsoft.UI.Xaml.Automation.Peers.AccessibilityView.Raw);
        for (var i = 0; i < Bars; i++)
        {
            var bar = new Rectangle { Width = 6, Height = BarHeight, RadiusX = 1.5, RadiusY = 1.5 };
            _bars.Add(bar);
            _meter.Children.Add(bar);
        }
        AutomationProperties.SetName(_picker, "Microphone to test");
        AutomationProperties.SetName(_start, "Start test");

        var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 16 };
        row.Children.Add(_meter);
        row.Children.Add(_start);
        Content = row;

        _start.Click += (_, _) => ToggleAsync().SafeFireAndForget("Toggle");
        _timer.Tick += (_, _) => Tick();
        Loaded += (_, _) => FillPickerAsync().SafeFireAndForget("FillPicker");
        Unloaded += (_, _) => Stop();
        ActualThemeChanged += (_, _) => Paint();
        Paint();
    }

    /// <summary>
    /// The list of Windows microphones, for a row of its own: visible only when Windows has several and none is named
    /// like the device.
    /// </summary>
    public ComboBox Picker => _picker;

    /// <summary>What the test says now (the row's description): how to start it, the advice while it runs, or what went wrong.</summary>
    public string Status { get; private set; } = IdleWords;

    /// <summary>Raised when <see cref="Status"/> changes.</summary>
    public event EventHandler? StatusChanged;

    /// <summary>Words in the device's name that pick its microphone first (e.g. the headset's name and maker).</summary>
    public IReadOnlyList<string> PreferredNames { get; set; } = [];

    public bool IsRunning => _graph is not null;

    private Task? _fill;

    /// <summary>List the microphones once (on load, or first thing when the test is started from elsewhere).</summary>
    private Task FillPickerAsync() => _fill ??= FillPickerCoreAsync();

    private async Task FillPickerCoreAsync()
    {
        try
        {
            var devices = await DeviceInformation.FindAllAsync(MediaDevice.GetAudioCaptureSelector());
            var defaultId = MediaDevice.GetDefaultAudioCaptureId(AudioDeviceRole.Communications);
            var items = devices.Where(d => d.IsEnabled).Select(d => new ComboBoxItem { Content = MicLevel.FriendlyName(d.Name), Tag = d }).ToList();
            foreach (var item in items)
            {
                _picker.Items.Add(item);
            }
            // The device's own microphone when one is named like it (the first name that matches wins).
            var named = PreferredNames
                .Where(n => n.Length > 3)
                .Select(n => items.FirstOrDefault(i => ((DeviceInformation)i.Tag).Name.Contains(n, StringComparison.OrdinalIgnoreCase)))
                .FirstOrDefault(i => i is not null);
            var pick = named
                ?? items.FirstOrDefault(i => ((DeviceInformation)i.Tag).Id == defaultId)
                ?? items.FirstOrDefault();
            _picker.SelectedItem = pick;
            // Only ask which microphone when Windows has several and none is named like this device.
            _picker.Visibility = named is null && items.Count > 1 ? Visibility.Visible : Visibility.Collapsed;
            if (pick is null)
            {
                _start.IsEnabled = false;
                SetStatus("Windows doesn't list any microphone.");
            }
        }
        catch (Exception ex)
        {
            SetStatus($"Couldn't list the microphones: {ex.Message}");
        }
    }

    private async Task ToggleAsync()
    {
        if (IsRunning)
        {
            Stop();
            return;
        }
        if ((_picker.SelectedItem as ComboBoxItem)?.Tag is not DeviceInformation device)
        {
            return;
        }
        _start.IsEnabled = false;
        try
        {
            var created = await AudioGraph.CreateAsync(new AudioGraphSettings(AudioRenderCategory.Media)
            {
                QuantumSizeSelectionMode = QuantumSizeSelectionMode.LowestLatency,
            });
            if (created.Status != AudioGraphCreationStatus.Success)
            {
                SetStatus("Windows couldn't start the sound system for the test.");
                return;
            }
            var graph = created.Graph;
            var input = await graph.CreateDeviceInputNodeAsync(MediaCategory.Communications, graph.EncodingProperties, device);
            if (input.Status != AudioDeviceNodeCreationStatus.Success)
            {
                graph.Dispose();
                SetStatus(input.Status == AudioDeviceNodeCreationStatus.AccessDenied
                    ? "Windows doesn't let Orlum use the microphone. Turn on microphone access for desktop apps in Settings > Privacy & security > Microphone."
                    : "Couldn't open that microphone. It may be in use or unplugged.");
                return;
            }
            _output = graph.CreateFrameOutputNode();
            input.DeviceInputNode.AddOutgoingConnection(_output);
            graph.QuantumStarted += OnQuantum;
            _graph = graph;
            graph.Start();
            _started = DateTime.UtcNow;
            _frames = 0;
            _error = null;
            _timer.Start();
            _ran = true;
            SetButton("Stop test");
            _picker.IsEnabled = false;
            Paint();
            SetStatus("Talk normally. Nothing is recorded.");
        }
        catch (Exception ex)
        {
            Stop();
            SetStatus($"Couldn't start the test: {ex.Message}");
        }
        finally
        {
            _start.IsEnabled = true;
        }
    }

    public void Stop()
    {
        _timer.Stop();
        if (_graph is { } graph)
        {
            _graph = null;
            graph.QuantumStarted -= OnQuantum;
            graph.Stop();
            graph.Dispose();
        }
        _output = null;
        _peak = 0;
        _shown = 0;
        SetButton("Start test");
        _picker.IsEnabled = true;
        Paint();
        if (_ran)
        {
            SetStatus("Test stopped. Press Start test to try again.");
        }
    }

    private void SetButton(string text)
    {
        _start.Content = text;
        AutomationProperties.SetName(_start, text);
    }

    private void OnQuantum(AudioGraph sender, object args)
    {
        if (_output is not { } output)
        {
            return;
        }
        try
        {
            using var frame = output.GetFrame();
            using var buffer = frame.LockBuffer(AudioBufferAccessMode.Read);
            using var reference = buffer.CreateReference();
            var access = WinRT.CastExtensions.As<IMemoryBufferByteAccess>(reference);
            access.GetBuffer(out var data, out var capacity);
            var count = (int)Math.Min(buffer.Length, capacity) / sizeof(float);
            if (count <= 0)
            {
                return;
            }
            var samples = new float[count];
            Marshal.Copy(data, samples, 0, count);
            var peak = 0f;
            foreach (var s in samples)
            {
                peak = Math.Max(peak, Math.Abs(s));
            }
            _peak = Math.Max(_peak, peak);
            _frames++;
        }
        catch (Exception ex)
        {
            _error ??= ex.Message;
        }
    }

    private void Tick()
    {
        if (_error is { } error)
        {
            Stop();
            SetStatus($"Couldn't read the microphone: {error}");
            return;
        }
        if (_frames == 0 && DateTime.UtcNow - _started > TimeSpan.FromSeconds(2))
        {
            Stop();
            SetStatus("No sound arrives from this microphone. It may be in use by another app, or switched off.");
            return;
        }
        var peak = _peak;
        _peak = 0;
        _shown = MicLevel.Smooth(_shown, MicLevel.FromPeak(peak));
        Paint();
        SetStatus(MicLevel.Words(_shown));
        if (DateTime.UtcNow - _started > MaxRun)
        {
            Stop();
        }
    }

    private void SetStatus(string text)
    {
        if (text == Status)
        {
            return;
        }
        Status = text;
        AutomationProperties.SetHelpText(this, text);
        AutomationProperties.SetItemStatus(_start, IsRunning ? text : "");
        StatusChanged?.Invoke(this, EventArgs.Empty);
    }

    /// <summary>Grey and flat while no test runs; while it runs, the bars up to the level light up.</summary>
    private void Paint()
    {
        var lit = MicLevel.LitBars(_shown, Bars, IsRunning);
        var on = ThemeBrushes.Resolve(this, _shown >= MicLevel.TooLoud ? Res.Brush.Warn : Res.Brush.Good);
        var off = ThemeBrushes.Resolve(this, Res.Brush.TextTertiary);
        for (var i = 0; i < _bars.Count; i++)
        {
            _bars[i].Fill = i < lit ? on : off;
            _bars[i].Opacity = i < lit ? 1 : 0.3;
        }
    }

    [ComImport]
    [Guid("5B0D3235-4DBA-4D44-865E-8F1D0E4FD04D")]
    [InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IMemoryBufferByteAccess
    {
        void GetBuffer(out IntPtr buffer, out uint capacity);
    }
}
