// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.ComponentModel;
using System.Diagnostics;
using Orlum.Client;

namespace Orlum.App.Services;

/// <summary>
/// Starts or restarts the installed Orlum Windows service when the person asks for it on the "service not available"
/// view. The service belongs to everyone on the PC, so Windows asks for administrator permission first (UAC). Never
/// used for a test instance.
/// </summary>
public static class ServiceControl
{
    /// <summary>Where to download Orlum (install or update).</summary>
    public const string DownloadUrl = SupportCliLocator.RepositoryUrl + "/releases/latest";

    /// <summary>
    /// Ask Windows to start (or restart) the service. Returns false when the person declined the permission prompt or
    /// the command could not run; the reconnect loop notices the service either way.
    /// </summary>
    public static bool TryStart(bool restart)
    {
        var verb = restart ? "Restart-Service" : "Start-Service";
        var psi = new ProcessStartInfo
        {
            FileName = Path.Combine(Environment.SystemDirectory, "WindowsPowerShell", "v1.0", "powershell.exe"),
            Arguments = $"-NoProfile -NonInteractive -WindowStyle Hidden -Command {verb} -Name {ServiceQuery.ServiceName}{(restart ? " -Force" : "")}",
            UseShellExecute = true,
            Verb = "runas",
            WindowStyle = ProcessWindowStyle.Hidden,
        };
        try
        {
            using var process = Process.Start(psi);
            return process is not null;
        }
        catch (Win32Exception ex)
        {
            // 1223: the person said no to the permission prompt.
            if (ex.NativeErrorCode != 1223)
            {
                AppLog.Error("Starting the Orlum service", ex);
            }
            return false;
        }
    }
}
