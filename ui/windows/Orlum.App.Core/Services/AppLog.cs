// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Diagnostics;

namespace Orlum.App.Services;

/// <summary>
/// Diagnostics for unexpected failures. The app writes its diagnostics to the debugger output (as the catalog
/// does with <see cref="Debug"/>); this uses <see cref="Trace"/> so release builds keep them (DebugView shows them).
/// </summary>
public static class AppLog
{
    /// <summary>Record an unexpected exception while doing <paramref name="what"/>.</summary>
    public static void Error(string what, Exception? ex)
    {
        var line = $"[orlum-ui] {what} failed: {ex}";
        Trace.WriteLine(line);
        WriteTestLog(line);
    }

    /// <summary>A test copy of the app (<c>ORLUM_INSTANCE</c>) also keeps its errors in <c>%ORLUM_HOME%\ui\app.log</c>.</summary>
    private static void WriteTestLog(string line)
    {
        var home = Environment.GetEnvironmentVariable("ORLUM_HOME");
        if (string.IsNullOrEmpty(home) || string.IsNullOrEmpty(Environment.GetEnvironmentVariable("ORLUM_INSTANCE")))
        {
            return;
        }
        try
        {
            Directory.CreateDirectory(Path.Combine(home, "ui"));
            File.AppendAllText(Path.Combine(home, "ui", "app.log"), $"{DateTime.Now:HH:mm:ss} {line}{Environment.NewLine}");
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            Trace.WriteLine($"[orlum-ui] writing the test log failed: {e}");
        }
    }
}

/// <summary>Helpers for tasks started from UI events.</summary>
public static class TaskExtensions
{
    /// <summary>
    /// Start <paramref name="task"/> without awaiting it, logging any failure (cancellation is ignored) instead of
    /// leaving it unobserved. Use this rather than discarding the task with <c>_ =</c>.
    /// </summary>
    public static void SafeFireAndForget(this Task task, string what)
    {
        ArgumentNullException.ThrowIfNull(task);
        _ = task.ContinueWith(t => AppLog.Error(what, t.Exception), CancellationToken.None,
            TaskContinuationOptions.OnlyOnFaulted | TaskContinuationOptions.ExecuteSynchronously, TaskScheduler.Default);
    }
}
