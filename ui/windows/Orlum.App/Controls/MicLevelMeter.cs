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
/// "Test my microphone": a live level from a Windows microphone, as a row of bars. The microphone is opened only while
/// the test runs (the user starts it; it stops on Stop, when the control unloads, or after two minutes). Nothing is
/// recorded or kept. The list names every microphone; the one whose name matches the device is chosen first.
/// </summary>
public sealed partial class MicLevelMeter : UserControl
{
    private const int Bars = 34;
    private static readonly TimeSpan MaxRun = TimeSpan.FromMinutes(2);

    private readonly List<Rectangle> _bars = [];
    private readonly ComboBox _picker = new() { MinWidth = 220, MaxWidth = 320 };
    private readonly Button _start = new() { Content = "Test my microphone", MinWidth = 160 };
    private readonly TextBlock _status = new() { TextWrapping = TextWrapping.Wrap };
    private readonly DispatcherTimer _timer = new() { Interval = TimeSpan.FromMilliseconds(50) };
    private AudioGraph? _graph;
    private AudioFrameOutputNode? _output;
    private DateTime _started;
    private float _peak;     // written on the audio thread, read on the UI thread
    private int _frames;     // audio blocks read since the test started (audio thread)
    private string? _error;  // why reading the audio failed (audio thread)
    private double _shown;   // decays smoothly
    private string _hint = "";

    public MicLevelMeter()
    {
        var meter = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 3, Height = 34, VerticalAlignment = VerticalAlignment.Bottom };
        AutomationProperties.SetAccessibilityView(meter, Microsoft.UI.Xaml.Automation.Peers.AccessibilityView.Raw);
        for (var i = 0; i < Bars; i++)
        {
            var bar = new Rectangle { Width = 7, Height = BarHeight(i), RadiusX = 2, RadiusY = 2, VerticalAlignment = VerticalAlignment.Bottom };
            _bars.Add(bar);
            meter.Children.Add(bar);
        }
        _status.Style = (Style)Application.Current.Resources[Res.TextStyle.Caption];
        ThemeBrushes.Bind(_status, TextBlock.ForegroundProperty, Res.Brush.TextSecondary);
        var label = new TextBlock { Text = "LEVEL", Style = (Style)Application.Current.Resources[Res.TextStyle.Small], FontWeight = Microsoft.UI.Text.FontWeights.SemiBold };
        ThemeBrushes.Bind(label, TextBlock.ForegroundProperty, Res.Brush.TextTertiary);
        AutomationProperties.SetName(_picker, "Microphone to test");

        var left = new StackPanel { Spacing = 8 };
        left.Children.Add(label);
        left.Children.Add(meter);
        left.Children.Add(_status);
        var right = new StackPanel { Spacing = 8, VerticalAlignment = VerticalAlignment.Center };
        right.Children.Add(_picker);
        right.Children.Add(_start);
        _start.HorizontalAlignment = HorizontalAlignment.Stretch;
        var grid = new Grid { ColumnSpacing = 20 };
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.Children.Add(left);
        Grid.SetColumn(right, 1);
        grid.Children.Add(right);
        Content = grid;
        AutomationProperties.SetName(this, "Microphone level");

        _start.Click += (_, _) => ToggleAsync().SafeFireAndForget("Toggle");
        _timer.Tick += (_, _) => Tick();
        Loaded += (_, _) => FillPickerAsync().SafeFireAndForget("FillPicker");
        Unloaded += (_, _) => Stop();
        ActualThemeChanged += (_, _) => Paint(0);
        Paint(0);
        SetStatus("Press Test and talk. Nothing is recorded.");
    }

    /// <summary>Words in the device's name that pick its microphone first (e.g. the headset's name and maker).</summary>
    public IReadOnlyList<string> PreferredNames { get; set; } = [];

    public bool IsRunning => _graph is not null;

    /// <summary>Start the test (no-op while it runs).</summary>
    public async Task StartAsync()
    {
        await FillPickerAsync();
        if (!IsRunning)
        {
            await ToggleAsync();
        }
    }

    private static double BarHeight(int i) => 12 + 22 * Math.Abs(Math.Sin(i * 0.9));

    private Task? _fill;

    /// <summary>List the microphones once (on load, or first thing when the test is started from elsewhere).</summary>
    private Task FillPickerAsync() => _fill ??= FillPickerCoreAsync();

    private async Task FillPickerCoreAsync()
    {
        try
        {
            var devices = await DeviceInformation.FindAllAsync(MediaDevice.GetAudioCaptureSelector());
            var defaultId = MediaDevice.GetDefaultAudioCaptureId(AudioDeviceRole.Communications);
            ComboBoxItem? pick = null;
            foreach (var d in devices.Where(d => d.IsEnabled))
            {
                var item = new ComboBoxItem { Content = d.Name, Tag = d };
                _picker.Items.Add(item);
                if (PreferredNames.Any(n => n.Length > 2 && d.Name.Contains(n, StringComparison.OrdinalIgnoreCase)))
                {
                    pick ??= item;
                }
            }
            pick ??= _picker.Items.OfType<ComboBoxItem>().FirstOrDefault(i => ((DeviceInformation)i.Tag).Id == defaultId)
                ?? _picker.Items.OfType<ComboBoxItem>().FirstOrDefault();
            _picker.SelectedItem = pick;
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
            _start.Content = "Stop";
            _picker.IsEnabled = false;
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
        _start.Content = "Test my microphone";
        _picker.IsEnabled = true;
        Paint(0);
        if (_hint.Length > 0)
        {
            SetStatus("Test stopped. Press Test and talk to try again.");
        }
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
        // -54 dB .. 0 dB onto 0..1, falling back slowly so speech reads as a steady level.
        var level = peak <= 0 ? 0 : Math.Clamp((20 * Math.Log10(peak) + 54) / 54, 0, 1);
        _shown = Math.Max(level, _shown - 0.04);
        Paint(_shown);
        var words = _shown switch
        {
            < 0.15 => "Can't hear you yet. Talk, or check the microphone isn't muted.",
            < 0.45 => "Quiet. Talk a little louder or raise the microphone volume.",
            < 0.9 => "Good level.",
            _ => "Too loud. Lower the microphone volume.",
        };
        if (words != _hint)
        {
            SetStatus(words);
        }
        if (DateTime.UtcNow - _started > MaxRun)
        {
            Stop();
        }
    }

    private void SetStatus(string text)
    {
        _hint = IsRunning ? text : "";
        _status.Text = text;
        AutomationProperties.SetHelpText(this, text);
    }

    private void Paint(double level)
    {
        var lit = (int)Math.Round(level * Bars);
        var on = ThemeBrushes.Resolve(this, level >= 0.9 ? Res.Brush.Warn : Res.Brush.Good);
        var off = ThemeBrushes.Resolve(this, Res.Brush.Well);
        for (var i = 0; i < _bars.Count; i++)
        {
            _bars[i].Fill = i < lit ? on : off;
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
