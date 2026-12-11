// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using System.Runtime.InteropServices;
using Lightsmith.Client;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.Windows.AppLifecycle;

namespace Lightsmith.App;

/// <summary>
/// Custom entry point (<c>DISABLE_XAML_GENERATED_MAIN</c>, design D6, task 5.1): single instance per
/// <c>LIGHTSMITH_INSTANCE</c>. A second launch redirects its activation to the running instance (which shows
/// its window, or exits for <c>--exit</c>) and quits before any UI is created.
/// </summary>
public static class Program
{
    /// <summary>Start hidden, with only the tray icon (used by the Run value).</summary>
    public const string TrayArg = "--tray";

    /// <summary>Ask the running instance to quit (for scripts and the installer); no-op if none runs.</summary>
    public const string ExitArg = "--exit";

    [STAThread]
    private static int Main(string[] args)
    {
        // What the XAML-generated Main does, plus the instance check in between.
        XamlCheckProcessRequirements();
        WinRT.ComWrappersSupport.InitializeComWrappers();

        if (RedirectedToRunningInstance())
        {
            return 0;
        }
        if (HasArg(args, ExitArg))
        {
            return 0; // nothing to exit
        }

        Application.Start(p =>
        {
            var context = new DispatcherQueueSynchronizationContext(DispatcherQueue.GetForCurrentThread());
            SynchronizationContext.SetSynchronizationContext(context);
            new App();
        });
        // Application.Exit() was called. Don't let a stray foreground thread keep the process alive.
        Environment.Exit(0);
        return 0;
    }

    /// <summary>True when <paramref name="args"/> (or a redirected command line) contains <paramref name="arg"/>.</summary>
    public static bool HasArg(IEnumerable<string> args, string arg) =>
        args.Any(a => string.Equals(a, arg, StringComparison.OrdinalIgnoreCase));

    /// <summary>Split a redirected launch's command line (it includes the exe path; only flags matter here).</summary>
    public static string[] SplitCommandLine(string? commandLine) =>
        (commandLine ?? "").Split(' ', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries)
            .Select(a => a.Trim('"'))
            .ToArray();

    private static string InstanceKey =>
        Environment.GetEnvironmentVariable(PipeName.InstanceEnv) is { Length: > 0 } i ? $"Lightsmith.UI.{i}" : "Lightsmith.UI";

    private static bool RedirectedToRunningInstance()
    {
        var activation = AppInstance.GetCurrent().GetActivatedEventArgs();
        var key = AppInstance.FindOrRegisterForKey(InstanceKey);
        if (key.IsCurrent)
        {
            return false;
        }

        // We were just launched by the user, so we may hand our foreground right to the running instance.
        AllowSetForegroundWindow(key.ProcessId);
        // Redirect off the STA thread; Thread.Join pumps COM on an STA, as the redirection requires.
        var redirect = new Thread(() =>
        {
            try
            {
                key.RedirectActivationToAsync(activation).AsTask().Wait(TimeSpan.FromSeconds(10));
            }
            catch (Exception)
            {
                // The other instance is gone or hung; nothing better to do than quit.
            }
        });
        redirect.Start();
        redirect.Join();
        return true;
    }

    [DllImport("Microsoft.ui.xaml.dll")]
    private static extern void XamlCheckProcessRequirements();

    [DllImport("user32.dll")]
    private static extern bool AllowSetForegroundWindow(uint processId);
}
