// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using System.Runtime.InteropServices;
using Lightsmith.Samples.Pages;
using Microsoft.UI;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media.Animation;

namespace Lightsmith.Samples;

/// <summary>Sample shell: Mica, a quiet title bar, and the left navigation.</summary>
public sealed partial class MainWindow : Window
{
    private static readonly Dictionary<string, Type> PagesByTag = new()
    {
        ["home"] = typeof(HomePage),
        ["mouse"] = typeof(MousePage),
        ["keyboard"] = typeof(KeyboardPage),
        ["headset"] = typeof(HeadsetPage),
        ["pc"] = typeof(PcPage),
    };

    [DllImport("user32.dll")]
    private static extern uint GetDpiForWindow(IntPtr hwnd);

    public MainWindow()
    {
        InitializeComponent();

        ExtendsContentIntoTitleBar = true;
        SetTitleBar(AppTitleBar);
        AppWindow.TitleBar.PreferredHeightOption = TitleBarHeightOption.Tall;
        AppWindow.SetIcon(Path.Combine(AppContext.BaseDirectory, "Assets", "Lightsmith.ico"));

        double scale = GetDpiForWindow(WinRT.Interop.WindowNative.GetWindowHandle(this)) / 96.0;
        if (scale <= 0) scale = 1;
        var (w, h) = App.StartSize;
        AppWindow.Resize(new Windows.Graphics.SizeInt32((int)(w * scale), (int)(h * scale)));
        if (AppWindow.Presenter is OverlappedPresenter presenter)
        {
            presenter.PreferredMinimumWidth = (int)(900 * scale);
            presenter.PreferredMinimumHeight = (int)(600 * scale);
        }

        Pal.Dark = RootGrid.ActualTheme == ElementTheme.Dark;
        StyleCaptionButtons();
        RootGrid.ActualThemeChanged += (_, _) =>
        {
            // The pages draw with theme colors chosen when they are built, so rebuild the current one.
            Pal.Dark = RootGrid.ActualTheme == ElementTheme.Dark;
            StyleCaptionButtons();
            if (ContentFrame.CurrentSourcePageType is { } page)
            {
                ContentFrame.Navigate(page, null, new SuppressNavigationTransitionInfo());
                ContentFrame.BackStack.Clear();
            }
        };

        Navigate(PagesByTag.ContainsKey(App.StartPage) ? App.StartPage : "home");
        // Start with focus on the selected item, without the keyboard focus ring.
        RootGrid.Loaded += (_, _) => (NavView.SelectedItem as Control)?.Focus(FocusState.Pointer);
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

    /// <summary>Open one of the screens by its tag (used by the Home tiles).</summary>
    public void Navigate(string tag)
    {
        var item = NavView.MenuItems.OfType<NavigationViewItem>().First(i => (string)i.Tag == tag);
        NavView.SelectedItem = item;
    }

    private void OnNavSelectionChanged(NavigationView sender, NavigationViewSelectionChangedEventArgs args)
    {
        if (args.SelectedItem is NavigationViewItem { Tag: string tag } && PagesByTag.TryGetValue(tag, out var page)
            && ContentFrame.CurrentSourcePageType != page)
        {
            ContentFrame.Navigate(page, null, new EntranceNavigationTransitionInfo());
        }
    }

    /// <summary>Ask for a name and add a new scene that starts as a copy of the current one.</summary>
    public async Task NewSceneAsync()
    {
        var box = new TextBox { PlaceholderText = "For example, Streaming", MaxLength = 14 };
        var dialog = new ContentDialog
        {
            XamlRoot = Content.XamlRoot,
            Title = "New scene",
            Content = new StackPanel
            {
                Spacing = 12,
                Children =
                {
                    new TextBlock { Text = "A scene remembers your lights, fan speeds and device settings. It starts as a copy of what you have now.", TextWrapping = TextWrapping.Wrap },
                    box,
                },
            },
            PrimaryButtonText = "Create",
            CloseButtonText = "Cancel",
            DefaultButton = ContentDialogButton.Primary,
        };
        var result = await dialog.ShowAsync();
        string name = box.Text.Trim();
        if (result == ContentDialogResult.Primary && name.Length > 0 && !AppState.Profiles.Contains(name))
        {
            AppState.Profiles.Add(name);
            AppState.Profile = name;
            AppState.LightsOff = false;
        }
        AppState.Notify();
    }
}
