// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.System;

namespace Lightsmith.SamplesPro.Screens;

/// <summary>A screen: one centred, scrolling column with a title on top.</summary>
public abstract class Screen
{
    private readonly List<DispatcherTimer> _timers = [];
    private readonly Grid _header;

    public ScrollViewer Root { get; }
    protected StackPanel Body { get; }
    protected TextBlock Subtitle { get; }

    protected Screen(string title, string subtitle)
    {
        var heading = Ui.T(title, 28, semi: true);
        heading.FontFamily = Ui.Display;
        Subtitle = Ui.T(subtitle, 14, Pal.Text2, wrap: true);
        _header = Ui.G("*,A", 16, Ui.V(4, heading, Subtitle));

        Body = new StackPanel { Width = 920, HorizontalAlignment = HorizontalAlignment.Center, Margin = new Thickness(0, 20, 0, 40) };
        Body.Children.Add(_header);
        Root = new ScrollViewer
        {
            Content = Body,
            VerticalScrollBarVisibility = ScrollBarVisibility.Auto,
            HorizontalScrollMode = ScrollMode.Disabled,
            HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled,
        };

        // One centred column, never wider than 920 and never touching the window edge.
        Root.SizeChanged += (_, e) => Body.Width = Math.Max(320, Math.Min(920, e.NewSize.Width - 64));
        Root.IsTabStop = true;
        Root.UseSystemFocusVisuals = false;
        Root.Loaded += (_, _) => Root.Focus(FocusState.Programmatic);

        if (App.StartScroll > 0)
        {
            double y = App.StartScroll;
            App.StartScroll = 0;
            Root.Loaded += (_, _) => Root.DispatcherQueue.TryEnqueue(Microsoft.UI.Dispatching.DispatcherQueuePriority.Low, () => Root.ChangeView(null, y, null, true));
        }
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

    protected DispatcherTimer Every(int milliseconds, Action tick)
    {
        var t = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(milliseconds) };
        t.Tick += (_, _) => tick();
        t.Start();
        _timers.Add(t);
        return t;
    }

    /// <summary>Connection line used under device names: a green dot and plain words.</summary>
    protected static StackPanel Connected(string how)
    {
        return Ui.H(8, Ui.Dot(Pal.Good), Ui.T(how, 13, Pal.Text2));
    }

    public virtual void OnKey(VirtualKey key, bool down) { }

    public virtual void Dispose()
    {
        foreach (var t in _timers) t.Stop();
        _timers.Clear();
    }
}
