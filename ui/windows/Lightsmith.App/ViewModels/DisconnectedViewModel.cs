// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using System.ComponentModel;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using Lightsmith.Client;

namespace Lightsmith.App.ViewModels;

/// <summary>State of the Disconnected page, derived from <see cref="Services.ConnectionService"/>.</summary>
public sealed partial class DisconnectedViewModel : ViewModelBase
{
    public DisconnectedViewModel()
    {
        Connection.PropertyChanged += OnConnectionChanged;
        Update();
    }

    [ObservableProperty]
    public partial string Title { get; private set; } = "";

    [ObservableProperty]
    public partial string Explanation { get; private set; } = "";

    [ObservableProperty]
    public partial string ErrorCode { get; private set; } = "";

    [ObservableProperty]
    public partial string ErrorMessage { get; private set; } = "";

    [ObservableProperty]
    public partial string? ErrorHint { get; private set; }

    [ObservableProperty]
    public partial bool HasError { get; private set; }

    [ObservableProperty]
    public partial bool IsUntrusted { get; private set; }

    [ObservableProperty]
    public partial bool IsConnecting { get; private set; }

    [ObservableProperty]
    public partial string RetryText { get; private set; } = "";

    /// <summary>Shown under the title when running against a test instance.</summary>
    public string? InstanceText => Connection.Instance is { } i ? $"Test instance \"{i}\" (pipe {PipeName.For(i)})" : null;

    [RelayCommand]
    private void Retry() => Connection.RetryNow();

    private void OnConnectionChanged(object? sender, PropertyChangedEventArgs e) => Update();

    private void Update()
    {
        var err = Connection.LastError;
        IsConnecting = Connection.IsConnecting;
        HasError = err is not null;
        IsUntrusted = err?.IsUntrustedServer == true;
        ErrorCode = err is null ? "" : err.Reason is null ? err.Code : $"{err.Code} ({err.Reason})";
        ErrorMessage = err?.Message ?? "";
        ErrorHint = err?.Hint;

        if (err is null)
        {
            Title = "Connecting to Lightsmith…";
            Explanation = "Looking for the Lightsmith service.";
        }
        else if (IsUntrusted)
        {
            Title = "Untrusted Lightsmith service";
            Explanation = "The program answering on the Lightsmith pipe is not the Lightsmith service or your own "
                + "daemon, so Lightsmith refused to talk to it. Stop that program and start the real service with "
                + "`lightsmithd start` from an elevated prompt.";
        }
        else
        {
            Title = "The Lightsmith service is not available";
            Explanation = Connection.Instance is null
                ? "Lightsmith needs its background service to control your lights. If it is not installed yet, run "
                  + "`lightsmithd install` from an elevated (administrator) prompt. If it is installed, start it "
                  + "with `lightsmithd start`."
                : $"No daemon is serving the test instance \"{Connection.Instance}\". Start one with "
                  + $"`lightsmithd run --virtual` and LIGHTSMITH_INSTANCE={Connection.Instance}.";
        }
        RetryText = IsConnecting
            ? "Connecting…"
            : $"Retrying automatically in {Math.Max(1, (int)Connection.RetryDelay.TotalSeconds)} s.";
    }
}
