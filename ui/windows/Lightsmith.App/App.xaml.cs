// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using System.Runtime.InteropServices;
using Lightsmith.App.Services;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.Windows.AppLifecycle;

namespace Lightsmith.App;

/// <summary>
/// Application entry. Owns the app-wide singletons (design D4: no DI container):
/// <see cref="Connection"/>, <see cref="Store"/>, <see cref="Navigation"/> and <see cref="MainWindow"/>.
/// </summary>
public partial class App : Application
{
    public App() => InitializeComponent();

    /// <summary>The running app instance.</summary>
    public static new App Current => (App)Application.Current;

    /// <summary>The pipe connection (connect, reconnect, notifications on the UI thread).</summary>
    public static ConnectionService Connection { get; private set; } = null!;

    /// <summary>Observable devices/state/profiles/effects that pages bind to.</summary>
    public static LightingStore Store { get; private set; } = null!;

    /// <summary>Navigation in the main window's frame; set when <see cref="MainWindow"/> is created.</summary>
    public static NavigationService Navigation { get; internal set; } = null!;

    /// <summary>The main window (single instance). Closing it hides it to the tray.</summary>
    public MainWindow? MainWindow { get; private set; }

    /// <summary>The tray icon, or null if it could not be created (then closing the window quits).</summary>
    public TrayService? Tray { get; private set; }

    private DispatcherQueue _dispatcher = null!;

    /// <summary>
    /// Set to true by <see cref="ExitApplication"/>. While false, <see cref="OnMainWindowClosing"/> may keep the
    /// app alive (close-to-tray, task 5.1).
    /// </summary>
    public bool IsExiting { get; private set; }

    protected override void OnLaunched(LaunchActivatedEventArgs args)
    {
        _dispatcher = DispatcherQueue.GetForCurrentThread();
        Connection = new ConnectionService(_dispatcher);
        Store = new LightingStore(Connection);

        MainWindow = new MainWindow();
        try
        {
            Tray = new TrayService(_dispatcher);
        }
        catch (Exception)
        {
            // No tray icon (e.g. no notification area): the app still works, closing the window quits it.
            Tray = null;
        }

        // Later launches (single instance, see Program) arrive here instead of starting a second process.
        AppInstance.GetCurrent().Activated += OnRedirectedActivation;

        Connection.Start();
        if (Tray is not null && Program.HasArg(Environment.GetCommandLineArgs().Skip(1), Program.TrayArg))
        {
            return; // `--tray`: start hidden; the window is shown on first Open.
        }
        MainWindow.Activate();
    }

    /// <summary>Another launch was redirected to us (raised on a background thread).</summary>
    private void OnRedirectedActivation(object? sender, AppActivationArguments e)
    {
        var argv = e.Data is Windows.ApplicationModel.Activation.ILaunchActivatedEventArgs launch
            ? Program.SplitCommandLine(launch.Arguments)
            : [];
        _dispatcher.TryEnqueue(() =>
        {
            if (Program.HasArg(argv, Program.ExitArg))
            {
                ExitApplication();
            }
            else if (!Program.HasArg(argv, Program.TrayArg))
            {
                ShowMainWindow();
            }
        });
    }

    /// <summary>Bring the main window to the front (restoring it if minimized or hidden).</summary>
    public void ShowMainWindow()
    {
        if (MainWindow is null || IsExiting)
        {
            return;
        }
        MainWindow.AppWindow.Show();
        if (MainWindow.AppWindow.Presenter is OverlappedPresenter { State: OverlappedPresenterState.Minimized } p)
        {
            p.Restore();
        }
        MainWindow.Activate();
        // Activate alone only flashes the taskbar button when another app is in the foreground; the tray click
        // or the redirecting launch (AllowSetForegroundWindow) gave us the right to take the foreground.
        SetForegroundWindow(WinRT.Interop.WindowNative.GetWindowHandle(MainWindow));
    }

    /// <summary>
    /// The ONE place that decides what closing the main window does. Called from
    /// <c>MainWindow.AppWindow.Closing</c>: hide to the tray, or quit when there is no tray icon or when
    /// <see cref="ExitApplication"/> is closing the window.
    /// </summary>
    internal void OnMainWindowClosing(AppWindow sender, AppWindowClosingEventArgs args)
    {
        if (IsExiting)
        {
            return;
        }
        if (Tray is null)
        {
            ExitApplication();
            return;
        }
        args.Cancel = true;
        sender.Hide();
    }

    /// <summary>
    /// Quit for real (tray "Exit", <c>--exit</c>, or closing the window without a tray icon): remove the tray
    /// icon, stop the connection, close the window, exit the process.
    /// </summary>
    public async void ExitApplication()
    {
        if (IsExiting)
        {
            return;
        }
        IsExiting = true;
        Tray?.Dispose();
        Tray = null;
        try
        {
            await Connection.StopAsync().WaitAsync(TimeSpan.FromSeconds(3));
        }
        catch (Exception)
        {
            // Exiting anyway.
        }
        MainWindow?.Close();
        Exit();
    }

    [DllImport("user32.dll")]
    private static extern bool SetForegroundWindow(IntPtr hwnd);
}
