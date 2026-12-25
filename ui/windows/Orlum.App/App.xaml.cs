// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Reflection;
using System.Runtime.InteropServices;
using Orlum.App.Services;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.Windows.AppLifecycle;

namespace Orlum.App;

/// <summary>
/// Application entry. Owns the app-wide singletons (design D4: no DI container): <see cref="Connection"/>,
/// <see cref="Store"/>, <see cref="Settings"/>, <see cref="Capabilities"/>, <see cref="Properties"/>,
/// <see cref="Catalog"/>, <see cref="Navigation"/>, <see cref="Shell"/> and <see cref="MainWindow"/>.
/// Pages read them directly (<c>App.Store.Devices</c>, <c>App.Properties.SetProperty(...)</c>).
/// </summary>
public partial class App : Application
{
    public App()
    {
        InitializeComponent();
        UnhandledException += OnUnhandledException;
        TaskScheduler.UnobservedTaskException += OnUnobservedTaskException;
        AppDomain.CurrentDomain.UnhandledException += (_, e) =>
            AppLog.Error("The app (terminating)", e.ExceptionObject as Exception);
    }

    /// <summary>
    /// Last line of defence for exceptions escaping UI handlers (async void included): log, tell the user, and keep
    /// running. An out-of-memory exception is left unhandled: the process cannot be trusted to continue.
    /// </summary>
    private void OnUnhandledException(object sender, Microsoft.UI.Xaml.UnhandledExceptionEventArgs e)
    {
        AppLog.Error($"A UI handler ({e.Message})", e.Exception);
        if (e.Exception is OutOfMemoryException)
        {
            return;
        }
        e.Handled = true;
        if (Shell is not null && !IsExiting)
        {
            try
            {
                Shell.ShowMessage(Microsoft.UI.Xaml.Controls.InfoBarSeverity.Error, "Something went wrong",
                    e.Exception?.Message ?? e.Message, key: "unhandled");
            }
            catch (Exception ex)
            {
                AppLog.Error("Showing the unhandled-exception message", ex);
            }
        }
    }

    /// <summary>A faulted task nobody awaited: log it and mark it observed so it cannot take the process down.</summary>
    private static void OnUnobservedTaskException(object? sender, UnobservedTaskExceptionEventArgs e)
    {
        AppLog.Error("A background task", e.Exception);
        e.SetObserved();
    }

    /// <summary>The running app instance.</summary>
    public static new App Current => (App)Application.Current;

    /// <summary>The pipe connection (connect, reconnect, notifications on the UI thread).</summary>
    public static ConnectionService Connection { get; private set; } = null!;

    /// <summary>Observable devices/state/profiles/effects that pages bind to.</summary>
    public static LightingStore Store { get; private set; } = null!;

    /// <summary>UI settings (<c>%LOCALAPPDATA%\Orlum\ui\settings.json</c>, design D10).</summary>
    public static SettingsService Settings { get; private set; } = null!;

    /// <summary>Capabilities of the connected daemon (design D12). Gate every phase 2 call on it.</summary>
    public static CapabilityService Capabilities { get; private set; } = null!;

    /// <summary>Device properties (descriptors, values, throttled writes, visibility-driven subscription).</summary>
    public static PropertyStore Properties { get; private set; } = null!;

    /// <summary>Newer versions of Orlum, from its GitHub releases.</summary>
    public static UpdateService Updates { get; private set; } = null!;

    /// <summary>The version of this app, such as <c>0.1.0-alpha.1</c>.</summary>
    public static string AppVersion { get; } = ReadAppVersion();

    /// <summary>The device catalog (art, callouts, connectors, zone layouts and friendly names).</summary>
    public static CatalogService Catalog => CatalogService.Shared;

    /// <summary>Navigation in the main window's frame; set when <see cref="MainWindow"/> is created.</summary>
    public static NavigationService Navigation { get; internal set; } = null!;

    /// <summary>The shell (sidebar, messages, profile switcher); set when <see cref="MainWindow"/> is created.</summary>
    public static MainWindow Shell { get; internal set; } = null!;

    /// <summary>
    /// True while the main window is shown and not minimized. Drives the <c>property.changed</c> subscription
    /// (design D8) and the preview timers (design D7). Changes raise <see cref="WindowVisibilityChanged"/>.
    /// </summary>
    public static bool IsWindowVisible { get; private set; }

    /// <summary>Raised on the UI thread when <see cref="IsWindowVisible"/> changes.</summary>
    public static event EventHandler? WindowVisibilityChanged;

    /// <summary>Called by the main window when it is shown, hidden, minimized or restored.</summary>
    internal static void SetWindowVisible(bool visible)
    {
        if (IsWindowVisible == visible)
        {
            return;
        }
        IsWindowVisible = visible;
        Properties.SetWindowVisibleAsync(visible).SafeFireAndForget("Updating property subscriptions");
        WindowVisibilityChanged?.Invoke(null, EventArgs.Empty);
    }

    /// <summary>The main window (single instance). Closing it hides it to the tray.</summary>
    public MainWindow? MainWindow { get; private set; }

    /// <summary>The tray icon, or null if it could not be created (then closing the window quits).</summary>
    public TrayService? Tray { get; private set; }

    /// <summary>Low-battery and device-disconnected notifications (task 5.2); null without a tray icon.</summary>
    public NotificationService? Notifications { get; private set; }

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
        Settings = new SettingsService();
        Capabilities = new CapabilityService(Connection);
        Properties = new PropertyStore(Connection, Store, Capabilities);
        new WindowsMicrophones(Store, Properties, _dispatcher).Start(); // the stores keep it alive
        _ = SensorHistory.Shared; // keep recent temperatures, loads and fan speeds for the charts from the start

        Updates = new UpdateService(_dispatcher);
        AutostartService.ApplyDefault();

        MainWindow = new MainWindow();
        InstallerRestart.Attach(WinRT.Interop.WindowNative.GetWindowHandle(MainWindow));
        try
        {
            Tray = new TrayService(_dispatcher);
        }
        catch (Exception)
        {
            // No tray icon (e.g. no notification area): the app still works, closing the window quits it.
            Tray = null;
        }
        if (Tray is not null)
        {
            Notifications = new NotificationService(_dispatcher);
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
    /// <c>MainWindow.AppWindow.Closing</c>: hide to the tray when "Keep running in the tray" is on
    /// (<see cref="UiSettings.KeepInTray"/>), or quit when it is off, when there is no tray icon, or when
    /// <see cref="ExitApplication"/> is closing the window.
    /// </summary>
    internal void OnMainWindowClosing(AppWindow sender, AppWindowClosingEventArgs args)
    {
        if (IsExiting)
        {
            return;
        }
        if (Tray is null || !Settings.Current.KeepInTray)
        {
            args.Cancel = true; // ExitApplication closes the window itself once the connection has stopped.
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
        try
        {
            Notifications?.Dispose();
            Notifications = null;
            Tray?.Dispose();
            Tray = null;
            await Connection.StopAsync().WaitAsync(TimeSpan.FromSeconds(3));
        }
        catch (Exception ex)
        {
            AppLog.Error("Shutting down", ex); // exiting anyway
        }
        MainWindow?.Close();
        Exit();
    }

    private static string ReadAppVersion()
    {
        var asm = typeof(App).Assembly;
        var infoVer = asm.GetCustomAttribute<AssemblyInformationalVersionAttribute>()?.InformationalVersion;
        if (infoVer is not null && infoVer.IndexOf('+', StringComparison.Ordinal) is >= 0 and var plus)
        {
            infoVer = infoVer[..plus];
        }
        return !string.IsNullOrWhiteSpace(infoVer) ? infoVer : asm.GetName().Version?.ToString(3) ?? "0.0.0";
    }

    [DllImport("user32.dll")]
    private static extern bool SetForegroundWindow(IntPtr hwnd);
}
