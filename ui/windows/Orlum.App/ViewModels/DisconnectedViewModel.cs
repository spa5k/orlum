// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.ComponentModel;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using Orlum.App.Services;
using Orlum.Client;

namespace Orlum.App.ViewModels;

/// <summary>
/// State of the "service not available" view, from <see cref="ConnectionService"/>: what is true in plain words
/// (<see cref="ServiceProblem.Describe"/>, where the cases live and are tested), the one button that fixes it, and the
/// technical text for "Details". The view goes away by itself when the connection comes back.
/// </summary>
public sealed partial class DisconnectedViewModel : ViewModelBase
{
    private ServiceProblem _problem = ServiceProblem.Describe(null, null, null, null);

    public DisconnectedViewModel()
    {
        Connection.PropertyChanged += OnConnectionChanged;
        Update();
    }

    [ObservableProperty]
    public partial string Title { get; private set; } = "";

    [ObservableProperty]
    public partial string Message { get; private set; } = "";

    /// <summary>Still waiting (connecting, starting, busy): a progress ring instead of the warning icon.</summary>
    [ObservableProperty]
    public partial bool IsWaiting { get; private set; }

    [ObservableProperty]
    public partial string? ActionLabel { get; private set; }

    [ObservableProperty]
    public partial bool HasAction { get; private set; }

    /// <summary>Code, message, hint and pipe of the last error, for "Details".</summary>
    [ObservableProperty]
    public partial string Details { get; private set; } = "";

    [ObservableProperty]
    public partial bool HasDetails { get; private set; }

    /// <summary>Try now instead of waiting for the next automatic attempt (always allowed: it only wakes the loop).</summary>
    [RelayCommand]
    private void Retry() => Connection.RetryNow();

    /// <summary>The fix button: start or restart the service, or open the download page.</summary>
    [RelayCommand]
    private void Act()
    {
        switch (_problem.Action)
        {
            case ServiceProblemAction.StartService:
            case ServiceProblemAction.RestartService:
                if (ServiceControl.TryStart(_problem.Action == ServiceProblemAction.RestartService))
                {
                    Connection.RetryNow();
                }
                break;
            case ServiceProblemAction.GetOrlum:
                _ = Windows.System.Launcher.LaunchUriAsync(new Uri(ServiceControl.DownloadUrl));
                break;
        }
    }

    private void OnConnectionChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName is nameof(ConnectionService.LastError) or nameof(ConnectionService.IsConnecting) or nameof(ConnectionService.IsConnected))
        {
            Update();
        }
    }

    private void Update()
    {
        var err = Connection.LastError;
        var instance = Connection.Instance;
        ServiceStateKind? state = null;
        if (err is { IsDaemonUnavailable: true } && instance is null && OperatingSystem.IsWindows())
        {
            state = ServiceQuery.QueryService().Kind;
        }
        _problem = ServiceProblem.Describe(err?.Code, err?.Reason, instance, state);
        Title = _problem.Title;
        Message = _problem.Message;
        IsWaiting = _problem.IsWaiting;
        ActionLabel = _problem.ActionLabel;
        HasAction = _problem.ActionLabel is not null;
        HasDetails = err is not null;
        Details = err is null ? "" : ServiceProblem.Details(err.Code, err.Reason, err.Message, err.Hint, PipeName.For(instance));
    }
}
