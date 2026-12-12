// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using System.Runtime.InteropServices;
using Lightsmith.Design.Screens;
using Microsoft.UI;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;

namespace Lightsmith.Design;

/// <summary>Shell: Mica, a quiet title bar, the left navigation with search, and the current screen.</summary>
public sealed partial class MainWindow : Window
{
    private static readonly string[] Tags = ["home", "mouse", "keyboard", "headset", "mic", "gpu", "pc", "health", "lighting", "scenes", "add", "settings"];

    /// <summary>What the search box knows about: plain words people might type, and where they lead.</summary>
    private static readonly (string Text, string Tag, int Tab)[] SearchIndex =
    [
        ("Home", "home", 0), ("Scenes", "scenes", 0), ("Mouse", "mouse", 0), ("Mouse buttons", "mouse", 0), ("Pointer speed (DPI)", "mouse", 0),
        ("Smoothness (polling rate)", "mouse", 0), ("Mouse battery", "mouse", 0), ("Keyboard", "keyboard", 0), ("Key colours", "keyboard", 0),
        ("Change what a key does", "keyboard", 0), ("Headset", "headset", 0), ("Equalizer", "headset", 0), ("Hear my voice (sidetone)", "headset", 0),
        ("Headset battery", "headset", 0), ("Microphone", "mic", 0), ("Microphone volume", "mic", 0), ("Mute microphone", "mic", 0), ("Test my mic", "mic", 0),
        ("Noise reduction", "mic", 0), ("Graphics card", "gpu", 0), ("Graphics card temperature", "gpu", 0), ("Cooling & lights", "pc", 0),
        ("Light strips", "pc", 0), ("Number of lights on a strip", "pc", 0), ("Fan speed", "pc", 1), ("Fan curve", "pc", 1), ("Temperatures", "health", 0),
        ("System health", "health", 0), ("Lighting", "lighting", 0), ("Light effects", "lighting", 0), ("Sync all devices", "lighting", 0),
        ("Brightness", "lighting", 0), ("Automation", "scenes", 0), ("New scene", "scenes", 0), ("Add a device", "add", 0), ("Help", "add", 0),
        ("My device isn't listed", "add", 0), ("Troubleshooting", "add", 0), ("Settings", "settings", 0), ("Theme (light or dark)", "settings", 0),
        ("Start with Windows", "settings", 0), ("Notifications", "settings", 0), ("Updates", "settings", 0), ("Privacy", "settings", 0), ("About Lightsmith", "settings", 0),
    ];

    private readonly DispatcherTimer _sampler = new() { Interval = TimeSpan.FromSeconds(1) };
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

        RootGrid.RequestedTheme = ThemeOf(State.Theme);
        Pal.Dark = RootGrid.ActualTheme == ElementTheme.Dark;
        StyleCaptionButtons();
        RootGrid.ActualThemeChanged += (_, _) =>
        {
            // Screens draw with colours chosen when they are built, so rebuild the current one in place.
            Pal.Dark = RootGrid.ActualTheme == ElementTheme.Dark;
            StyleCaptionButtons();
            if (_screen != null) App.StartScroll = _screen.Root.VerticalOffset;
            Show(_tag, animate: false);
        };

        // Typing on the real keyboard gives feedback on the Keyboard screen.
        RootGrid.AddHandler(UIElement.KeyDownEvent, new KeyEventHandler((_, e) => _screen?.OnKey(e.Key, true)), true);
        RootGrid.AddHandler(UIElement.KeyUpEvent, new KeyEventHandler((_, e) => _screen?.OnKey(e.Key, false)), true);

        // Nothing animates while the window is hidden or minimised.
        VisibilityChanged += (_, e) => { if (_screen != null) _screen.Paused = !e.Visible; };

        _sampler.Tick += (_, _) => State.Sample();
        _sampler.Start();
        Closed += (_, _) =>
        {
            _sampler.Stop();
            _screen?.Dispose();
        };

        Navigate(Tags.Contains(App.StartPage) ? App.StartPage : "home");
    }

    private static ElementTheme ThemeOf(int choice) => choice switch { 1 => ElementTheme.Light, 2 => ElementTheme.Dark, _ => ElementTheme.Default };

    /// <summary>Switch between following Windows, light and dark, straight away.</summary>
    public void ApplyTheme() => RootGrid.RequestedTheme = ThemeOf(State.Theme);

    public ElementTheme CurrentTheme => RootGrid.ActualTheme;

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

    /// <summary>Open a screen by its tag (also used by rows and tiles on other screens).</summary>
    public void Navigate(string tag, int tab = -1)
    {
        if (tab >= 0) App.StartTab = tab;
        var item = NavView.MenuItems.Concat(NavView.FooterMenuItems).OfType<NavigationViewItem>().First(i => (string)i.Tag == tag);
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
            "mic" => new MicrophoneScreen(),
            "gpu" => new GraphicsScreen(),
            "pc" => new PcScreen(),
            "health" => new HealthScreen(),
            "lighting" => new LightingScreen(),
            "scenes" => new ScenesScreen(),
            "add" => new AddDeviceScreen(),
            "settings" => new SettingsScreen(),
            _ => new HomeScreen(),
        };
        _screen.Paused = !Visible;
        Host.Children.Clear();
        Host.Children.Add(_screen.Root);
        if (animate) Ui.Enter(_screen.Root);
    }

    // ---- Search ---------------------------------------------------------------------------------

    private static List<(string Text, string Tag, int Tab)> Find(string query)
    {
        query = query.Trim();
        if (query.Length == 0) return [];
        return [.. SearchIndex.Where(e => e.Text.Contains(query, StringComparison.OrdinalIgnoreCase)).Take(7)];
    }

    private void OnSearchTextChanged(AutoSuggestBox sender, AutoSuggestBoxTextChangedEventArgs args)
    {
        if (args.Reason != AutoSuggestionBoxTextChangeReason.UserInput) return;
        var hits = Find(sender.Text);
        sender.ItemsSource = hits.Count > 0 ? hits.Select(h => h.Text).ToList() : sender.Text.Trim().Length > 0 ? new List<string> { "Nothing found" } : null;
    }

    private void OnSearchSubmitted(AutoSuggestBox sender, AutoSuggestBoxQuerySubmittedEventArgs args)
    {
        string text = args.ChosenSuggestion as string ?? args.QueryText;
        var hit = SearchIndex.FirstOrDefault(e => e.Text.Equals(text, StringComparison.OrdinalIgnoreCase));
        if (hit.Tag == null)
        {
            var hits = Find(text);
            if (hits.Count == 0) return;
            hit = hits[0];
        }
        sender.Text = "";
        sender.ItemsSource = null;
        Navigate(hit.Tag, hit.Tab);
    }
}
