// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Runtime.InteropServices;

namespace Orlum.App.Services;

/// <summary>
/// Lets the installer replace the app while it runs. Windows Installer asks each window of a program that is in the way
/// to close and starts the program again afterwards. Without this, "Keep running in the tray" only hides the window and
/// the installer finds the files still in use.
/// </summary>
internal static class InstallerRestart
{
    private const uint WmQueryEndSession = 0x0011;
    private const uint WmEndSession = 0x0016;
    private const nint EndSessionCloseApp = 0x1;

    /// <summary>Not after a crash, a hang or a restart of the PC: only when an installer closed the app.</summary>
    private const uint RestartForInstallerOnly = 0x1 | 0x2 | 0x8;

    private static readonly SubclassProc Proc = OnMessage; // kept alive for as long as the window

    /// <summary>Watch the main window's messages.</summary>
    public static void Attach(nint window) => SetWindowSubclass(window, Proc, 1, 0);

    private static nint OnMessage(nint window, uint message, nint wParam, nint lParam, nuint id, nuint data)
    {
        if ((lParam & EndSessionCloseApp) != 0)
        {
            if (message == WmQueryEndSession)
            {
                _ = RegisterApplicationRestart(App.IsWindowVisible ? "" : Program.TrayArg, RestartForInstallerOnly);
                return 1;
            }
            if (message == WmEndSession && wParam != 0)
            {
                App.Current.ExitApplication();
                return 0;
            }
        }
        return DefSubclassProc(window, message, wParam, lParam);
    }

    private delegate nint SubclassProc(nint window, uint message, nint wParam, nint lParam, nuint id, nuint data);

    [DllImport("comctl32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool SetWindowSubclass(nint window, SubclassProc proc, nuint id, nuint data);

    [DllImport("comctl32.dll")]
    private static extern nint DefSubclassProc(nint window, uint message, nint wParam, nint lParam);

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)]
    private static extern int RegisterApplicationRestart(string commandLine, uint flags);
}
