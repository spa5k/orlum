// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.ComponentModel;
using System.Runtime.InteropServices;
using H.NotifyIcon.Core;
using Orlum.Client;
using Microsoft.UI.Dispatching;

namespace Orlum.App.Services;

/// <summary>
/// The notification-area icon (design D6; redesign task 5.1). <c>H.NotifyIcon</c>'s core <see cref="TrayIcon"/> owns
/// the <c>Shell_NotifyIconW</c> registration (including re-adding the icon after an Explorer restart); the context
/// menu is a native Win32 popup menu built fresh every time it opens, so the profiles (display names, sidebar order,
/// the current one checked) and the enabled state always match <see cref="App.Store"/> and <see cref="App.Connection"/>.
/// Menu: Open Orlum, the profiles, Turn all lights off, Exit. Notifications (<see cref="Notify"/>) are shown from
/// this icon (failed menu actions, <see cref="NotificationService"/>).
/// Created, used and disposed on the UI thread only.
/// </summary>
public sealed class TrayService : IDisposable
{
    private const uint CmdOpen = 1;
    private const uint CmdOff = 2;
    private const uint CmdExit = 3;
    private const uint CmdProfileBase = 100;
    private const int MaxInlineProfiles = 10;

    private readonly DispatcherQueue _dispatcher;
    private readonly TrayIcon _icon;
    private readonly IntPtr _hIcon;
    private readonly string _baseTip;
    private bool _menuOpen;
    private bool _disposed;

    public TrayService(DispatcherQueue dispatcher)
    {
        _dispatcher = dispatcher;
        _baseTip = App.Connection.Instance is { } i ? $"Orlum [{i}]" : "Orlum";

        var iconPath = Path.Combine(AppContext.BaseDirectory, "Assets", "Orlum.ico");
        _hIcon = Native.LoadImageW(IntPtr.Zero, iconPath, Native.IMAGE_ICON,
            Native.GetSystemMetrics(Native.SM_CXSMICON), Native.GetSystemMetrics(Native.SM_CYSMICON), Native.LR_LOADFROMFILE);
        if (_hIcon == IntPtr.Zero)
        {
            throw new InvalidOperationException($"cannot load tray icon {iconPath} (error {Marshal.GetLastPInvokeError()})");
        }

        // The notification-area GUID is bound by Windows to the exe path, so derive it from the path (a dev
        // build and an installed copy must not share one) and from the test instance (two instances coexist).
        var name = $"Orlum.UI|{App.Connection.Instance}|{Environment.ProcessPath}";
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
        // Profiles in the same order and with the same names as the sidebar switcher (design D3, task 5.1).
        var profiles = connected ? ProfileService.Ordered(App.Store.Profiles).ToList() : [];
        var active = App.Store.ActiveProfile;

        var menu = Native.CreatePopupMenu();
        var sub = IntPtr.Zero;
        try
        {
            Native.AppendMenuW(menu, Native.MF_STRING, CmdOpen, "Open Orlum");
            Native.SetMenuDefaultItem(menu, CmdOpen, 0);
            Native.AppendMenuW(menu, Native.MF_SEPARATOR, 0, null);
            if (profiles.Count == 0)
            {
                Native.AppendMenuW(menu, Native.MF_STRING | Native.MF_GRAYED, 0, connected ? "No profiles yet" : "Not connected");
            }
            else
            {
                // Up to MaxInlineProfiles profiles sit in the menu itself; a longer list goes into a "Profiles" submenu.
                var target = menu;
                if (profiles.Count > MaxInlineProfiles)
                {
                    sub = Native.CreatePopupMenu();
                    target = sub;
                }
                for (var i = 0; i < profiles.Count; i++)
                {
                    var flags = Native.MF_STRING | (profiles[i].Name == active ? Native.MF_CHECKED : 0);
                    // '&' would be taken as an accelerator prefix.
                    Native.AppendMenuW(target, flags, CmdProfileBase + (uint)i, ProfileService.DisplayName(profiles[i]).Replace("&", "&&", StringComparison.Ordinal));
                }
                if (sub != IntPtr.Zero)
                {
                    Native.AppendMenuW(menu, Native.MF_POPUP, (nuint)sub, "Profiles");
                    sub = IntPtr.Zero; // owned by `menu` now
                }
            }
            Native.AppendMenuW(menu, Native.MF_SEPARATOR, 0, null);
            Native.AppendMenuW(menu, Native.MF_STRING | (connected ? 0 : Native.MF_GRAYED), CmdOff, "Turn all lights off");
            Native.AppendMenuW(menu, Native.MF_SEPARATOR, 0, null);
            Native.AppendMenuW(menu, Native.MF_STRING, CmdExit, "Exit");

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
                    // Same as the master switch: remembers the lighting (so "Lights on" brings it back), then
                    // state.off for selector "all".
                    MasterLights.TurnOffAsync().SafeFireAndForget("TurnOff");
                    break;
                case CmdExit:
                    App.Current.ExitApplication();
                    break;
                case var c when c >= CmdProfileBase && c - CmdProfileBase < profiles.Count:
                    var profile = profiles[(int)(c - CmdProfileBase)];
                    var display = ProfileService.DisplayName(profile);
                    RunAsync($"Switching to {display}", async cl =>
                    {
                        var result = await cl.LoadProfileAsync(profile.Name, wait: true);
                        if (result.Failures.Any())
                        {
                            Notify($"{display} is on, but not on every device",
                                string.Join("\n", result.Failures.Select(f => $"{App.Store.FindDevice(f.Id)?.Name ?? f.Id}: {f.Message ?? "it did not respond"}")),
                                NotificationIcon.Warning);
                        }
                    }).SafeFireAndForget("Switching profile from the tray");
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
    internal async Task RunAsync(string what, Func<OrlumClient, Task> action)
    {
        try
        {
            await action(App.Connection.RequireClient());
        }
        catch (OrlumException e)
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
