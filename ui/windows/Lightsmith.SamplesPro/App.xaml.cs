// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Microsoft.UI.Xaml;

namespace Lightsmith.SamplesPro;

/// <summary>
/// Design sample: mock data only, never talks to the Lightsmith service or to hardware.
/// Optional arguments (handy for screenshots): <c>--page home|mouse|keyboard|headset|pc</c>,
/// <c>--theme light|dark</c>, <c>--size WxH</c>, <c>--tab N</c>, <c>--scroll N</c>, <c>--demo</c>.
/// </summary>
public partial class App : Application
{
    public static MainWindow? Window { get; private set; }
    public static string StartPage { get; private set; } = "home";
    public static int StartTab { get; set; }
    public static double StartScroll { get; set; }
    public static bool Demo { get; private set; }
    public static (int W, int H) StartSize { get; private set; } = (1280, 820);

    public App()
    {
        InitializeComponent();

        var a = Environment.GetCommandLineArgs();
        for (int i = 1; i < a.Length; i++)
        {
            string next = i + 1 < a.Length ? a[i + 1] : "";
            switch (a[i])
            {
                case "--page": StartPage = next.ToLowerInvariant(); break;
                case "--tab": if (int.TryParse(next, out int tab)) StartTab = tab; break;
                case "--scroll": if (double.TryParse(next, out double scroll)) StartScroll = scroll; break;
                case "--demo": Demo = true; break;
                case "--size":
                    var p = next.Split('x');
                    if (p.Length == 2 && int.TryParse(p[0], out int w) && int.TryParse(p[1], out int h)) StartSize = (w, h);
                    break;
                case "--theme":
                    // Without this argument the app follows the Windows theme.
                    if (next.Equals("light", StringComparison.OrdinalIgnoreCase)) RequestedTheme = ApplicationTheme.Light;
                    else if (next.Equals("dark", StringComparison.OrdinalIgnoreCase)) RequestedTheme = ApplicationTheme.Dark;
                    break;
            }
        }
    }

    protected override void OnLaunched(LaunchActivatedEventArgs args)
    {
        Pal.Dark = RequestedTheme == ApplicationTheme.Dark;
        Window = new MainWindow();
        Window.Activate();
    }
}
