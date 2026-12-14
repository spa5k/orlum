// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using System.Runtime.InteropServices;
using Lightsmith.SamplesPro.Screens;
using Microsoft.UI;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;

namespace Lightsmith.SamplesPro;

/// <summary>Shell: Mica, a quiet title bar, the left navigation and the current screen.</summary>
public sealed partial class MainWindow : Window
{
    private Screen? _screen;
    private string _tag = "";

    [DllImport("user32.dll")]
    private static extern uint GetDpiForWindow(IntPtr hwnd);

    public MainWindow()
    {
        InitializeComponent();

        ExtendsContentIntoTitleBar = true;
        SetTitleBar(AppTitleBar);
        AppWindow.SetIcon(Path.Combine(AppContext.BaseDirectory, "Assets", "Lightsmith.ico"));

        double scale = GetDpiForWindow(WinRT.Interop.WindowNative.GetWindowHandle(this)) / 96.0;
        if (scale <= 0) scale = 1;
        var (w, h) = App.StartSize;
        AppWindow.Resize(new Windows.Graphics.SizeInt32((int)(w * scale), (int)(h * scale)));
        if (AppWindow.Presenter is OverlappedPresenter presenter)
        {
            presenter.PreferredMinimumWidth = (int)(960 * scale);
            presenter.PreferredMinimumHeight = (int)(640 * scale);
        }

        Pal.Dark = RootGrid.ActualTheme == ElementTheme.Dark;
        StyleCaptionButtons();
        RootGrid.ActualThemeChanged += (_, _) =>
        {
            // Screens draw with colours chosen when they are built, so rebuild the current one.
            Pal.Dark = RootGrid.ActualTheme == ElementTheme.Dark;
            StyleCaptionButtons();
            Show(_tag, animate: false);
        };

        // Typing on the real keyboard gives feedback on the Keyboard screen.
        RootGrid.AddHandler(UIElement.KeyDownEvent, new KeyEventHandler((_, e) => _screen?.OnKey(e.Key, true)), true);
        RootGrid.AddHandler(UIElement.KeyUpEvent, new KeyEventHandler((_, e) => _screen?.OnKey(e.Key, false)), true);

        Closed += (_, _) => _screen?.Dispose();
        Navigate(App.StartPage is "home" or "mouse" or "keyboard" or "headset" or "pc" ? App.StartPage : "home");
    }

    private void StyleCaptionButtons()
    {
        var tb = AppWindow.TitleBar;
        var fg = Pal.Dark ? Colors.White : Colors.Black;
        tb.ButtonBackgroundColor = Colors.Transparent;
        tb.ButtonInactiveBackgroundColor = Colors.Transparent;
        tb.ButtonForegroundColor = fg;
        tb.ButtonHoverForegroundColor = fg;
        tb.ButtonPressedForegroundColor = fg;
        tb.ButtonHoverBackgroundColor = Windows.UI.Color.FromArgb(0x18, fg.R, fg.G, fg.B);
        tb.ButtonPressedBackgroundColor = Windows.UI.Color.FromArgb(0x10, fg.R, fg.G, fg.B);
        tb.ButtonInactiveForegroundColor = Colors.Gray;
    }

    /// <summary>Open a screen by its tag (also used by the Home rows).</summary>
    public void Navigate(string tag)
    {
        var item = NavView.MenuItems.OfType<NavigationViewItem>().First(i => (string)i.Tag == tag);
        if (ReferenceEquals(NavView.SelectedItem, item)) Show(tag, animate: true);
        else NavView.SelectedItem = item;
    }

    private void OnNavSelectionChanged(NavigationView sender, NavigationViewSelectionChangedEventArgs args)
    {
        if (args.SelectedItem is NavigationViewItem { Tag: string tag }) Show(tag, animate: true);
    }

    private void Show(string tag, bool animate)
    {
        _screen?.Dispose();
        _tag = tag;
        _screen = tag switch
        {
            "mouse" => new MouseScreen(),
            "keyboard" => new KeyboardScreen(),
            "headset" => new HeadsetScreen(),
            "pc" => new PcScreen(),
            _ => new HomeScreen(this),
        };
        Host.Children.Clear();
        Host.Children.Add(_screen.Root);
        if (animate) Ui.Enter(_screen.Root);
    }
}
