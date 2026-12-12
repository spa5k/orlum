// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Windows.System;

namespace Lightsmith.Design.Screens;

/// <summary>A screen: one centred, scrolling column with a title on top.</summary>
public abstract class Screen
{
    private readonly List<DispatcherTimer> _timers = [];
    private readonly List<Action<double, double>> _frames = [];
    private readonly Grid _header;
    private bool _rendering;
    private double _last;
    private double _startScroll;

    public ScrollViewer Root { get; }
    protected StackPanel Body { get; }
    protected TextBlock Subtitle { get; }

    /// <summary>Set while the window is hidden or minimised, so nothing animates unseen.</summary>
    public bool Paused { get; set; }

    protected static MainWindow Window => App.Window!;

    protected Screen(string title, string? subtitle)
    {
        var heading = Ui.Big(title, 28);
        Subtitle = Ui.T(subtitle ?? "", 14, Pal.Text2, wrap: true);
        Subtitle.Visibility = subtitle == null ? Visibility.Collapsed : Visibility.Visible;
        _header = Ui.G("*,A", 16, Ui.V(4, heading, Subtitle));

        Body = new StackPanel { Width = 880, HorizontalAlignment = HorizontalAlignment.Center, Margin = new Thickness(0, 20, 0, 48) };
        Body.Children.Add(_header);
        Root = new ScrollViewer
        {
            Content = Body,
            VerticalScrollBarVisibility = ScrollBarVisibility.Auto,
            HorizontalScrollMode = ScrollMode.Disabled,
            HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled,
        };

        // One centred column, never wider than 880 and never touching the window edge.
        Root.SizeChanged += (_, e) => Body.Width = Math.Max(320, Math.Min(880, e.NewSize.Width - 64));
        Root.IsTabStop = true;
        Root.UseSystemFocusVisuals = false;
        Root.Loaded += (_, _) => Root.Focus(FocusState.Programmatic);

        if (App.StartScroll > 0)
        {
            _startScroll = App.StartScroll;
            App.StartScroll = 0;
            Root.Loaded += (_, _) => ScrollToStart();
        }
    }

    /// <summary>Apply the <c>--scroll</c> argument (for screenshots). Screens whose content grows later call it again.</summary>
    protected void ScrollToStart()
    {
        if (_startScroll <= 0) return;
        double y = _startScroll;
        Root.DispatcherQueue.TryEnqueue(Microsoft.UI.Dispatching.DispatcherQueuePriority.Low, () => Root.ChangeView(null, y, null, true));
    }

    protected void HeaderRight(FrameworkElement el)
    {
        el.VerticalAlignment = VerticalAlignment.Center;
        _header.Children.Add(el.At(1));
    }

    protected void Add(params UIElement[] items)
    {
        foreach (var i in items) Body.Children.Add(i);
    }

    /// <summary>Run something on a timer for as long as this screen is shown.</summary>
    protected DispatcherTimer Every(int milliseconds, Action tick)
    {
        var t = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(milliseconds) };
        t.Tick += (_, _) => { if (!Paused) tick(); };
        t.Start();
        _timers.Add(t);
        return t;
    }

    /// <summary>Run something about 30 times a second (time, seconds since the last call) while this screen is shown.</summary>
    protected void Frame(Action<double, double> tick)
    {
        _frames.Add(tick);
        if (_rendering) return;
        _rendering = true;
        _last = State.Seconds;
        CompositionTarget.Rendering += OnRendering;
    }

    private void OnRendering(object? sender, object e)
    {
        if (Paused) { _last = State.Seconds; return; }
        double now = State.Seconds, dt = now - _last;
        if (dt < 0.03) return;
        _last = now;
        dt = Math.Min(dt, 0.1);
        foreach (var f in _frames) f(now, dt);
    }

    /// <summary>The centred picture at the top of a device screen, with its name and status beneath.</summary>
    protected static StackPanel Hero(FrameworkElement picture, string model, params FrameworkElement[] status)
    {
        var name = Ui.Big(model, 20).Center();
        var line = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 12, HorizontalAlignment = HorizontalAlignment.Center };
        for (int i = 0; i < status.Length; i++)
        {
            if (i > 0) line.Children.Add(Ui.T("·", 13, Pal.Text3));
            status[i].VerticalAlignment = VerticalAlignment.Center;
            line.Children.Add(status[i]);
        }
        picture.HorizontalAlignment = HorizontalAlignment.Center;
        var sp = Ui.V(0, picture, name.Mar(0, 16, 0, 6), line);
        sp.Margin = new Thickness(0, 12, 0, 4);
        return sp;
    }

    /// <summary>A battery ring with the percentage inside and a line of plain words beside it.</summary>
    protected static StackPanel BatteryStatus(int pct, string remaining)
    {
        var ring = new Ring(pct / 100.0, 40, 4, pct <= 20 ? Pal.Bad : Pal.Accent, Ui.T($"{pct}", 12, semi: true));
        return Ui.H(10, ring, Ui.V(0, Ui.T($"Battery {pct}%", 13), Ui.T(remaining, 12, Pal.Text2)).Mid());
    }

    /// <summary>Says whether a device follows the shared lighting, with a link to the Lighting screen.</summary>
    protected static FrameworkElement SyncNote()
    {
        var link = new HyperlinkButton { Content = "Open Lighting", Padding = new Thickness(6, 2, 6, 3), FontSize = 12 };
        link.Click += (_, _) => Window.Navigate("lighting");
        var text = Ui.T(State.Sync ? "Synced with all devices. Changes here apply everywhere." : "This device has its own lighting.", 12, Pal.Text2, wrap: true);
        return Ui.G("A,*,A", 8, Ui.Icon(State.Sync ? "" : "", 14, Pal.Text2), text, link);
    }

    public virtual void OnKey(VirtualKey key, bool down) { }

    public virtual void Dispose()
    {
        foreach (var t in _timers) t.Stop();
        _timers.Clear();
        if (_rendering) CompositionTarget.Rendering -= OnRendering;
        _rendering = false;
        _frames.Clear();
    }
}
