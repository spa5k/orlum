// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Lightsmith.App.Services;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;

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

    /// <summary>The main window (single instance). Tray code (task 5.x) shows/hides it.</summary>
    public MainWindow? MainWindow { get; private set; }

    /// <summary>
    /// Set to true by <see cref="ExitApplication"/>. While false, <see cref="OnMainWindowClosing"/> may keep the
    /// app alive (close-to-tray, task 5.1).
    /// </summary>
    public bool IsExiting { get; private set; }

    protected override void OnLaunched(LaunchActivatedEventArgs args)
    {
        var dispatcher = DispatcherQueue.GetForCurrentThread();
        Connection = new ConnectionService(dispatcher);
        Store = new LightingStore(Connection);

        // TRAY EXTENSION POINT (task 5.1): single-instance redirection and `--tray` (start hidden) go here,
        // before the window is activated.
        MainWindow = new MainWindow();
        Connection.Start();
        MainWindow.Activate();
    }

    /// <summary>Bring the main window to the front (restoring it if minimized or hidden).</summary>
    public void ShowMainWindow()
    {
        if (MainWindow is null)
        {
            return;
        }
        MainWindow.AppWindow.Show();
        if (MainWindow.AppWindow.Presenter is OverlappedPresenter { State: OverlappedPresenterState.Minimized } p)
        {
            p.Restore();
        }
        MainWindow.Activate();
    }

    /// <summary>
    /// The ONE place that decides what closing the main window does. Called from
    /// <c>MainWindow.AppWindow.Closing</c>. Today closing quits the app. Task 5.1 (close-to-tray) changes it to:
    /// <c>if (!IsExiting) { args.Cancel = true; sender.Hide(); }</c>.
    /// </summary>
    internal void OnMainWindowClosing(AppWindow sender, AppWindowClosingEventArgs args)
    {
        if (!IsExiting)
        {
            ExitApplication();
        }
    }

    /// <summary>Quit for real (tray "Exit" calls this): stop the connection, close the window, exit.</summary>
    public void ExitApplication()
    {
        if (IsExiting)
        {
            return;
        }
        IsExiting = true;
        _ = Connection.StopAsync();
        // TRAY EXTENSION POINT (task 5.2): dispose the tray icon here.
        MainWindow?.Close();
        Exit();
    }
}
