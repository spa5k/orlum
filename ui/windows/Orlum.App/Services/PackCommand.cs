// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.ComponentModel;
using System.Diagnostics;

namespace Orlum.App.Services;

/// <summary>How a <see cref="PackCommand"/> ended.</summary>
public enum PackCommandResult
{
    Done,

    /// <summary>The person said no to the Windows permission prompt.</summary>
    Declined,
    Failed,
}

/// <summary>
/// Keeps or removes a protocol pack, or switches a driver, when the person asks for it on a page. The service takes
/// that only from an administrator and the app isn't one, so this runs <c>orlum pack keep|remove</c> or
/// <c>orlum driver enable|disable</c> with Windows' permission prompt. Only the <c>orlum.exe</c> that was installed with the app is run as administrator, never one from
/// <c>PATH</c>, where any program could have put it.
/// </summary>
public static class PackCommand
{
    private static readonly TimeSpan Timeout = TimeSpan.FromSeconds(60);

    /// <summary>The <c>orlum.exe</c> of this installation, or null (a build that runs from its own folder).</summary>
    public static string? CliPath => App.Connection.Instance is null
        ? SupportCliLocator.FindInstalledCliPath()
        : SupportCliLocator.FindCliPath();

    public static Task<PackCommandResult> KeepAsync(string id) => RunAsync("pack keep", id);

    public static Task<PackCommandResult> RemoveAsync(string id) => RunAsync("pack remove", id);

    /// <summary>Switch a driver on or off. Its devices are opened or released at once.</summary>
    public static Task<PackCommandResult> SwitchDriverAsync(string driver, bool on) =>
        RunAsync(on ? "driver enable" : "driver disable", driver);

    private static async Task<PackCommandResult> RunAsync(string verb, string id)
    {
        if (CliPath is not { } cli || !PackWords.IsPackId(id))
        {
            return PackCommandResult.Failed;
        }
        // A test instance belongs to the person who started it: no administrator, and the command needs its variables,
        // which a command with a permission prompt doesn't get.
        var elevate = App.Connection.Instance is null;
        var psi = new ProcessStartInfo
        {
            FileName = cli,
            Arguments = $"{verb} {id}",
            UseShellExecute = elevate,
            Verb = elevate ? "runas" : "",
            CreateNoWindow = true,
            WindowStyle = ProcessWindowStyle.Hidden,
        };
        try
        {
            using var process = Process.Start(psi);
            if (process is null)
            {
                return PackCommandResult.Failed;
            }
            using var limit = new CancellationTokenSource(Timeout);
            await process.WaitForExitAsync(limit.Token);
            return process.ExitCode == 0 ? PackCommandResult.Done : PackCommandResult.Failed;
        }
        catch (Win32Exception ex) when (ex.NativeErrorCode == 1223)
        {
            return PackCommandResult.Declined;
        }
        catch (Exception ex) when (ex is Win32Exception or InvalidOperationException or OperationCanceledException)
        {
            AppLog.Error($"orlum {verb}", ex);
            return PackCommandResult.Failed;
        }
    }
}
