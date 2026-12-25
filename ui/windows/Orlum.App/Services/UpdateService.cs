// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.ComponentModel;
using System.Diagnostics;
using H.NotifyIcon.Core;
using Microsoft.UI.Dispatching;

namespace Orlum.App.Services;

/// <summary>
/// Newer versions of Orlum. Looks once a day while "Check automatically" is on, says so once per version, and installs
/// one only when the person asks. The work is done by <c>orlum update</c> of this installation, so the app and the
/// command line behave the same. A test instance (<c>ORLUM_INSTANCE</c>) never looks by itself. UI thread only.
/// </summary>
public sealed class UpdateService
{
    private static readonly TimeSpan FirstCheck = TimeSpan.FromSeconds(30);
    private static readonly TimeSpan CheckInterval = TimeSpan.FromDays(1);

    private readonly DispatcherQueueTimer _timer;

    public UpdateService(DispatcherQueue dispatcher)
    {
        _timer = dispatcher.CreateTimer();
        _timer.Interval = FirstCheck;
        _timer.IsRepeating = true;
        _timer.Tick += (_, _) =>
        {
            _timer.Interval = CheckInterval;
            if (App.Settings.Current.CheckForUpdates && !IsBusy)
            {
                CheckAsync().SafeFireAndForget("Looking for updates");
            }
        };
        if (App.Connection.Instance is null)
        {
            _timer.Start();
        }
    }

    public UpdateState State { get; private set; }

    /// <summary>The newer version, or null while none is known.</summary>
    public NewVersion? Latest { get; private set; }

    public bool IsBusy => State is UpdateState.Checking or UpdateState.Installing;

    /// <summary>Raised when <see cref="State"/> or <see cref="Latest"/> changes.</summary>
    public event EventHandler? Changed;

    /// <summary>Ask GitHub whether there is a newer version.</summary>
    public async Task CheckAsync()
    {
        if (IsBusy)
        {
            return;
        }
        Set(UpdateState.Checking);
        try
        {
            Latest = UpdateWords.Parse(await RunAsync("--json update --check", TimeSpan.FromMinutes(1)));
        }
        catch (Exception ex) when (IsExpected(ex))
        {
            AppLog.Error("Looking for updates", ex);
            Set(UpdateState.CheckFailed);
            return;
        }
        Set(Latest is null ? UpdateState.UpToDate : UpdateState.Available);
        if (Latest is { } latest && !App.IsWindowVisible && App.Settings.Current.NotifiedUpdate != latest.Version)
        {
            App.Current.Tray?.Notify($"Orlum {latest.Version} is available", "Open Orlum to update.", NotificationIcon.Info);
            App.Settings.SetNotifiedUpdate(latest.Version);
        }
    }

    /// <summary>
    /// Download the newer version and start its installer. The installer closes this app and opens it again.
    /// </summary>
    public async Task InstallAsync()
    {
        if (IsBusy)
        {
            return;
        }
        Set(UpdateState.Installing);
        try
        {
            Latest = UpdateWords.Parse(await RunAsync("--json update", TimeSpan.FromMinutes(20)));
        }
        catch (Exception ex) when (IsExpected(ex))
        {
            AppLog.Error("Updating", ex);
            Set(UpdateState.InstallFailed);
            return;
        }
        // Still here after a while: the person said no to Windows' question, so offer it again.
        await Task.Delay(TimeSpan.FromMinutes(2));
        Set(Latest is null ? UpdateState.UpToDate : UpdateState.Available);
    }

    private void Set(UpdateState state)
    {
        State = state;
        Changed?.Invoke(this, EventArgs.Empty);
    }

    private static bool IsExpected(Exception ex) =>
        ex is Win32Exception or InvalidOperationException or OperationCanceledException or FormatException;

    /// <summary>Run this installation's <c>orlum.exe</c>, never one from <c>PATH</c>, and return what it prints.</summary>
    private static async Task<string> RunAsync(string arguments, TimeSpan timeout)
    {
        var cli = SupportCliLocator.FindInstalledCliPath()
            ?? throw new InvalidOperationException("orlum.exe is not next to the app");
        using var process = Process.Start(new ProcessStartInfo
        {
            FileName = cli,
            Arguments = arguments,
            UseShellExecute = false,
            CreateNoWindow = true,
            RedirectStandardOutput = true,
            RedirectStandardError = true,
        }) ?? throw new InvalidOperationException("orlum.exe did not start");
        using var limit = new CancellationTokenSource(timeout);
        var errors = process.StandardError.ReadToEndAsync(limit.Token);
        var output = await process.StandardOutput.ReadToEndAsync(limit.Token);
        await process.WaitForExitAsync(limit.Token);
        return process.ExitCode == 0
            ? output
            : throw new InvalidOperationException($"orlum {arguments} failed: {(await errors).Trim()}");
    }
}
