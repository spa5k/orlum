// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.Client;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml.Controls;

namespace Orlum.App.Services;

/// <summary>
/// The pages' latest-wins throttles for lighting changes (sliders, quick clicks): each posts a piece of work, at
/// most one runs at a time, at least <see cref="Interval"/> apart, and failures are shown on the UI thread.
/// </summary>
public static class UiThrottle
{
    /// <summary>The usual time between two sends.</summary>
    public static readonly TimeSpan Interval = TimeSpan.FromMilliseconds(50);

    /// <summary>A throttle whose failures are shown as a warning titled <paramref name="title"/>.</summary>
    public static LatestWinsThrottle<Func<CancellationToken, Task>> WarnOnFailure(DispatcherQueue dispatcher, string title) =>
        Create(ex => dispatcher.TryEnqueue(() => App.Shell.ShowMessage(InfoBarSeverity.Warning, title, ex.Message)));

    /// <summary>A throttle whose daemon errors are shown as "Couldn't change the lights".</summary>
    public static LatestWinsThrottle<Func<CancellationToken, Task>> ReportLightsErrors(DispatcherQueue dispatcher) =>
        Create(ex =>
        {
            if (ex is OrlumException le)
            {
                dispatcher.TryEnqueue(() => App.Shell.ShowError("Couldn't change the lights", le));
            }
        });

    private static LatestWinsThrottle<Func<CancellationToken, Task>> Create(Action<Exception> onError) =>
        new(Interval, (work, ct) => work(ct), onError);
}
