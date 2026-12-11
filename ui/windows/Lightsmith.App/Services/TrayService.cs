// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using System.ComponentModel;
using System.Runtime.InteropServices;
using H.NotifyIcon.Core;
using Lightsmith.Client;
using Microsoft.UI.Dispatching;

namespace Lightsmith.App.Services;

/// <summary>
/// The notification-area icon (design D6, task 5.2). <c>H.NotifyIcon</c>'s core <see cref="TrayIcon"/> owns the
/// <c>Shell_NotifyIconW</c> registration (including re-adding the icon after an Explorer restart); the context
/// menu is a native Win32 popup menu built fresh every time it opens, so the profile list and the enabled
/// state always match <see cref="App.Store"/> and <see cref="App.Connection"/>.
/// Created, used and disposed on the UI thread only.
/// </summary>
public sealed class TrayService : IDisposable
{
    private const uint CmdOpen = 1;
    private const uint CmdOff = 2;
    private const uint CmdExit = 3;
    private const uint CmdProfileBase = 100;

    private readonly DispatcherQueue _dispatcher;
    private readonly TrayIcon _icon;
    private readonly IntPtr _hIcon;
    private readonly string _baseTip;
    private bool _menuOpen;
    private bool _disposed;

    public TrayService(DispatcherQueue dispatcher)
    {
        _dispatcher = dispatcher;
        _baseTip = App.Connection.Instance is { } i ? $"Lightsmith [{i}]" : "Lightsmith";

        var iconPath = Path.Combine(AppContext.BaseDirectory, "Assets", "Lightsmith.ico");
        _hIcon = Native.LoadImageW(IntPtr.Zero, iconPath, Native.IMAGE_ICON,
            Native.GetSystemMetrics(Native.SM_CXSMICON), Native.GetSystemMetrics(Native.SM_CYSMICON), Native.LR_LOADFROMFILE);
        if (_hIcon == IntPtr.Zero)
        {
            throw new InvalidOperationException($"cannot load tray icon {iconPath} (error {Marshal.GetLastPInvokeError()})");
        }

        // The notification-area GUID is bound by Windows to the exe path, so derive it from the path (a dev
        // build and an installed copy must not share one) and from the test instance (two instances coexist).
        var name = $"Lightsmith.UI|{App.Connection.Instance}|{Environment.ProcessPath}";
        try
        {
            _icon = new TrayIcon(name)
            {
                Icon = _hIcon,
                ToolTip = TooltipText(),
                UseStandardTooltip = true,
            };
            _icon.MessageWindow.MouseEventReceived += OnMouse;
            _icon.MessageWindow.KeyboardEventReceived += OnKeyboard;
            _icon.Create();
        }
        catch
        {
            _icon?.Dispose();
            Native.DestroyIcon(_hIcon);
            throw;
        }

        App.Connection.PropertyChanged += OnConnectionChanged;
    }

    public void Dispose()
    {
        if (_disposed)
        {
            return;
        }
        _disposed = true;
        App.Connection.PropertyChanged -= OnConnectionChanged;
        _icon.MessageWindow.MouseEventReceived -= OnMouse;
        _icon.MessageWindow.KeyboardEventReceived -= OnKeyboard;
        _icon.Dispose(); // removes the icon (no ghost icon left in the notification area)
        Native.DestroyIcon(_hIcon);
    }

    /// <summary>Show a balloon notification from the tray icon (used for failed menu actions).</summary>
    public void Notify(string title, string message, NotificationIcon kind = NotificationIcon.Error)
    {
        if (_disposed)
        {
            return;
        }
        try
        {
            _icon.ShowNotification(title, message, kind);
        }
        catch (Exception)
        {
            // Notifications are best effort (e.g. disabled by policy).
        }
    }

    private string TooltipText() => App.Connection.IsConnected ? _baseTip : $"{_baseTip} (disconnected)";

    private void OnConnectionChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (!_disposed && e.PropertyName == nameof(ConnectionService.IsConnected))
        {
            _icon.UpdateToolTip(TooltipText());
        }
    }

    private void OnMouse(object? sender, MessageWindow.MouseEventReceivedEventArgs e)
    {
        switch (e.MouseEvent)
        {
            case MouseEvent.IconLeftMouseUp:
            case MouseEvent.IconLeftDoubleClick:
            case MouseEvent.IconDoubleClick:
            case MouseEvent.BalloonToolTipClicked:
                OnUi(() => App.Current.ShowMainWindow());
                break;
            case MouseEvent.IconRightMouseUp:
                OnUi(ShowMenu);
                break;
        }
    }

    private void OnKeyboard(object? sender, MessageWindow.KeyboardEventReceivedEventArgs e)
    {
        switch (e.KeyboardEvent)
        {
            case KeyboardEvent.ContextMenu:
                OnUi(ShowMenu);
                break;
            case KeyboardEvent.Select:
            case KeyboardEvent.KeySelect:
                OnUi(() => App.Current.ShowMainWindow());
                break;
        }
    }

    /// <summary>Build the menu from the current store/connection state, track it, and run the chosen command.</summary>
    private void ShowMenu()
    {
        if (_disposed || _menuOpen)
        {
            return;
        }
        var connected = App.Connection.IsConnected;
        var profiles = App.Store.Profiles.Select(p => p.Name).ToList();
        var active = App.Store.ActiveProfile;

        var menu = Native.CreatePopupMenu();
        var sub = Native.CreatePopupMenu();
        try
        {
            Native.AppendMenuW(menu, Native.MF_STRING, CmdOpen, "Open Lightsmith");
            Native.SetMenuDefaultItem(menu, CmdOpen, 0);
            if (profiles.Count == 0)
            {
                Native.AppendMenuW(sub, Native.MF_STRING | Native.MF_GRAYED, 0, connected ? "No profiles" : "Not connected");
            }
            for (var i = 0; i < profiles.Count; i++)
            {
                var flags = Native.MF_STRING
                    | (connected ? 0 : Native.MF_GRAYED)
                    | (profiles[i] == active ? Native.MF_CHECKED : 0);
                // '&' would be taken as an accelerator prefix.
                Native.AppendMenuW(sub, flags, CmdProfileBase + (uint)i, profiles[i].Replace("&", "&&"));
            }
            Native.AppendMenuW(menu, Native.MF_POPUP, (nuint)sub, "Profiles");
            Native.AppendMenuW(menu, Native.MF_STRING | (connected ? 0 : Native.MF_GRAYED), CmdOff, "Turn all off");
            Native.AppendMenuW(menu, Native.MF_SEPARATOR, 0, null);
            Native.AppendMenuW(menu, Native.MF_STRING, CmdExit, "Exit");
            sub = IntPtr.Zero; // owned by `menu` now

            // Standard notification-area menu dance: the owner must be foreground so the menu closes on an
            // outside click, and WM_NULL afterwards (KB135788).
            var owner = _icon.WindowHandle;
            Native.GetCursorPos(out var pt);
            Native.SetForegroundWindow(owner);
            _menuOpen = true;
            var cmd = Native.TrackPopupMenuEx(menu,
                Native.TPM_RETURNCMD | Native.TPM_NONOTIFY | Native.TPM_RIGHTBUTTON | Native.TPM_BOTTOMALIGN,
                pt.X, pt.Y, owner, IntPtr.Zero);
            _menuOpen = false;
            Native.PostMessageW(owner, Native.WM_NULL, 0, 0);

            switch ((uint)cmd)
            {
                case 0:
                    break;
                case CmdOpen:
                    App.Current.ShowMainWindow();
                    break;
                case CmdOff:
                    _ = RunAsync("Turn all off", c => c.OffAsync("all"));
                    break;
                case CmdExit:
                    App.Current.ExitApplication();
                    break;
                case var c when c >= CmdProfileBase && c - CmdProfileBase < profiles.Count:
                    var name = profiles[(int)(c - CmdProfileBase)];
                    _ = RunAsync($"Load profile \"{name}\"", cl => cl.LoadProfileAsync(name));
                    break;
            }
        }
        finally
        {
            _menuOpen = false;
            Native.DestroyMenu(menu);
            if (sub != IntPtr.Zero)
            {
                Native.DestroyMenu(sub);
            }
        }
    }

    /// <summary>Run a client call from the menu; failures become a balloon instead of a crash.</summary>
    internal async Task RunAsync(string what, Func<LightsmithClient, Task> action)
    {
        try
        {
            await action(App.Connection.RequireClient());
        }
        catch (LightsmithException e)
        {
            Notify($"{what} failed", e.Hint is { Length: > 0 } h ? $"{e.Message}\n{h}" : e.Message);
        }
        catch (Exception e)
        {
            Notify($"{what} failed", e.Message);
        }
    }

    private void OnUi(Action action)
    {
        if (!_dispatcher.TryEnqueue(() => action()))
        {
            // Dispatcher shut down: the app is exiting.
        }
    }

    private static class Native
    {
        public const uint IMAGE_ICON = 1;
        public const uint LR_LOADFROMFILE = 0x10;
        public const int SM_CXSMICON = 49;
        public const int SM_CYSMICON = 50;
        public const uint MF_STRING = 0x0;
        public const uint MF_GRAYED = 0x1;
        public const uint MF_CHECKED = 0x8;
        public const uint MF_POPUP = 0x10;
        public const uint MF_SEPARATOR = 0x800;
        public const uint TPM_RIGHTBUTTON = 0x2;
        public const uint TPM_BOTTOMALIGN = 0x20;
        public const uint TPM_NONOTIFY = 0x80;
        public const uint TPM_RETURNCMD = 0x100;
        public const uint WM_NULL = 0;

        [StructLayout(LayoutKind.Sequential)]
        public struct POINT
        {
            public int X;
            public int Y;
        }

        [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        public static extern IntPtr LoadImageW(IntPtr hInst, string name, uint type, int cx, int cy, uint fuLoad);

        [DllImport("user32.dll")]
        public static extern bool DestroyIcon(IntPtr hIcon);

        [DllImport("user32.dll")]
        public static extern int GetSystemMetrics(int index);

        [DllImport("user32.dll")]
        public static extern IntPtr CreatePopupMenu();

        [DllImport("user32.dll", CharSet = CharSet.Unicode)]
        public static extern bool AppendMenuW(IntPtr hMenu, uint flags, nuint idNewItem, string? item);

        [DllImport("user32.dll")]
        public static extern bool SetMenuDefaultItem(IntPtr hMenu, uint item, uint byPos);

        [DllImport("user32.dll")]
        public static extern bool DestroyMenu(IntPtr hMenu);

        [DllImport("user32.dll")]
        public static extern int TrackPopupMenuEx(IntPtr hMenu, uint flags, int x, int y, IntPtr hwnd, IntPtr tpmParams);

        [DllImport("user32.dll")]
        public static extern bool GetCursorPos(out POINT pt);

        [DllImport("user32.dll")]
        public static extern bool SetForegroundWindow(IntPtr hwnd);

        [DllImport("user32.dll")]
        public static extern bool PostMessageW(IntPtr hwnd, uint msg, nuint wParam, nint lParam);
    }
}
