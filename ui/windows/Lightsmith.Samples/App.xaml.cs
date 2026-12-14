// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Microsoft.UI.Xaml;

namespace Lightsmith.Samples;

/// <summary>
/// Design samples: mock data only. Optional arguments (handy for screenshots):
/// <c>--page home|mouse|keyboard|headset|pc</c>, <c>--tab N</c>, <c>--size WxH</c>,
/// <c>--theme light|dark</c>, <c>--scroll N</c>.
/// </summary>
public partial class App : Application
{
    public static MainWindow? Window { get; private set; }
    public static string StartPage { get; private set; } = "home";
    public static int StartTab { get; set; }
    public static double StartScroll { get; set; }
    public static (int w, int h) StartSize { get; private set; } = (1280, 820);

    public App()
    {
        InitializeComponent();

        var a = Environment.GetCommandLineArgs();
        for (int i = 1; i < a.Length - 1; i++)
        {
            switch (a[i])
            {
                case "--page": StartPage = a[i + 1].ToLowerInvariant(); break;
                case "--tab": if (int.TryParse(a[i + 1], out int tab)) StartTab = tab; break;
                case "--scroll": if (double.TryParse(a[i + 1], out double scroll)) StartScroll = scroll; break;
                case "--size":
                    var p = a[i + 1].Split('x');
                    if (p.Length == 2 && int.TryParse(p[0], out int w) && int.TryParse(p[1], out int h)) StartSize = (w, h);
                    break;
                case "--theme":
                    // Without this argument the app follows the Windows theme.
                    if (a[i + 1].Equals("light", StringComparison.OrdinalIgnoreCase)) RequestedTheme = ApplicationTheme.Light;
                    else if (a[i + 1].Equals("dark", StringComparison.OrdinalIgnoreCase)) RequestedTheme = ApplicationTheme.Dark;
                    break;
            }
        }
    }

    protected override void OnLaunched(LaunchActivatedEventArgs args)
    {
        Pal.Dark = RequestedTheme == ApplicationTheme.Dark;
        AppState.ApplyProfile("Gaming");
        Window = new MainWindow();
        Window.Activate();
    }
}
