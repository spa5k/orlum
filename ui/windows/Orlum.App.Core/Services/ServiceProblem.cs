// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.Client;

namespace Orlum.App.Services;

/// <summary>What is wrong while the app can't use the Orlum service.</summary>
public enum ServiceProblemKind
{
    /// <summary>The first attempt is still running.</summary>
    Connecting,

    /// <summary>The Windows service is starting.</summary>
    Starting,

    /// <summary>The Windows service is not installed.</summary>
    NotInstalled,

    /// <summary>The Windows service is installed but stopped.</summary>
    Stopped,

    /// <summary>The service runs but does not answer on its pipe (or timed out).</summary>
    NotResponding,

    /// <summary>The service is overloaded for a moment.</summary>
    Busy,

    /// <summary>The service speaks another protocol version than this app.</summary>
    DifferentVersion,

    /// <summary>The program on the pipe is not the Orlum service.</summary>
    Untrusted,

    /// <summary>The service refused this session (not the interactive user).</summary>
    NoAccess,

    /// <summary>A test instance (<c>ORLUM_INSTANCE</c>) has no service.</summary>
    TestServiceMissing,

    /// <summary>Anything else.</summary>
    Other,
}

/// <summary>The one button that fixes the problem, besides "Try again".</summary>
public enum ServiceProblemAction
{
    None,

    /// <summary>Start the Windows service (asks for administrator permission).</summary>
    StartService,

    /// <summary>Restart the Windows service (asks for administrator permission).</summary>
    RestartService,

    /// <summary>Open the download page to install or update Orlum.</summary>
    GetOrlum,
}

/// <summary>
/// The "service not available" view in plain words: a title saying what is true, one or two sentences saying what to
/// press, the one button that fixes it, and whether the app is still waiting (a progress ring instead of a warning).
/// The technical text (code, message, hint, pipe) is shown separately, under "Details".
/// </summary>
public sealed record ServiceProblem(ServiceProblemKind Kind, string Title, string Message, ServiceProblemAction Action, bool IsWaiting)
{
    /// <summary>The label of <see cref="Action"/>'s button, or null for none.</summary>
    public string? ActionLabel => Action switch
    {
        ServiceProblemAction.StartService => "Start Orlum",
        ServiceProblemAction.RestartService => "Restart Orlum",
        ServiceProblemAction.GetOrlum => Kind == ServiceProblemKind.DifferentVersion ? "Get the latest Orlum" : "Download Orlum",
        _ => null,
    };

    /// <summary>Protocol version mismatch: <c>unsupported</c> with reason <c>protocol_version</c> from <c>daemon.hello</c>.</summary>
    public const string ProtocolVersionReason = "protocol_version";

    /// <summary>
    /// Describe the state. <paramref name="code"/> and <paramref name="reason"/> come from the last error (null when
    /// there was none yet); <paramref name="service"/> is the Windows service state, queried only for the installed
    /// service (null for a test instance or when unknown).
    /// </summary>
    public static ServiceProblem Describe(string? code, string? reason, string? instance, ServiceStateKind? service)
    {
        if (code is null)
        {
            return new(ServiceProblemKind.Connecting, "Connecting to Orlum", "This takes a moment.", ServiceProblemAction.None, true);
        }
        if (code == ErrorCodes.PermissionDenied && reason == ErrorReasons.UntrustedServer)
        {
            return new(ServiceProblemKind.Untrusted, "Orlum doesn't trust the service it found",
                "Another program is answering in place of the Orlum service, so Orlum won't use it. Restart your PC. "
                + "If this keeps happening, install Orlum again.", ServiceProblemAction.GetOrlum, false);
        }
        if (code == ErrorCodes.PermissionDenied)
        {
            return new(ServiceProblemKind.NoAccess, "Orlum can't reach its service",
                "The Orlum service only answers the person signed in at this PC. Open Orlum in your own Windows session.",
                ServiceProblemAction.None, false);
        }
        if (code == ErrorCodes.Unsupported && reason == ProtocolVersionReason)
        {
            return new(ServiceProblemKind.DifferentVersion, "Orlum needs updating",
                "This app and the Orlum service on this PC are from different versions. Install the latest Orlum to update both.",
                ServiceProblemAction.GetOrlum, false);
        }
        if (reason == ErrorReasons.Busy)
        {
            return new(ServiceProblemKind.Busy, "Orlum is busy", "It answers again in a moment.", ServiceProblemAction.None, true);
        }
        if (instance is not null)
        {
            return new(ServiceProblemKind.TestServiceMissing, "Orlum's test service isn't running",
                $"Start the test service \"{instance}\" to use your devices.", ServiceProblemAction.None, false);
        }
        if (reason == ErrorReasons.Timeout)
        {
            return NotResponding();
        }
        if (code != ErrorCodes.DaemonUnavailable)
        {
            return new(ServiceProblemKind.Other, "Orlum isn't working right now",
                "Orlum can't use its service. Restart your PC. If this keeps happening, install Orlum again.",
                ServiceProblemAction.None, false);
        }
        return service switch
        {
            ServiceStateKind.NotInstalled => new(ServiceProblemKind.NotInstalled, "Orlum isn't installed completely",
                "Orlum needs its service to talk to your devices, and it isn't on this PC. Install Orlum again to add it.",
                ServiceProblemAction.GetOrlum, false),
            ServiceStateKind.Stopped => new(ServiceProblemKind.Stopped, "Orlum isn't running",
                "The Orlum service, which talks to your devices, is turned off. Press Start Orlum. Windows asks for your permission first.",
                ServiceProblemAction.StartService, false),
            ServiceStateKind.StartPending => new(ServiceProblemKind.Starting, "Orlum is starting",
                "Your devices are back in a few seconds.", ServiceProblemAction.None, true),
            ServiceStateKind.Running => NotResponding(),
            _ => new(ServiceProblemKind.Other, "Orlum isn't running",
                "Orlum can't reach its service. Press Restart Orlum. Windows asks for your permission first.",
                ServiceProblemAction.RestartService, false),
        };
    }

    private static ServiceProblem NotResponding() =>
        new(ServiceProblemKind.NotResponding, "Orlum isn't responding",
            "The Orlum service is on but doesn't answer. Press Restart Orlum. Windows asks for your permission first.",
            ServiceProblemAction.RestartService, false);

    /// <summary>The technical text for "Details": code (reason), message, hint and the pipe, one per line.</summary>
    public static string Details(string? code, string? reason, string? message, string? hint, string pipe)
    {
        var lines = new List<string>();
        if (code is not null)
        {
            lines.Add(reason is null ? code : $"{code} ({reason})");
        }
        if (!string.IsNullOrWhiteSpace(message))
        {
            lines.Add(message);
        }
        if (!string.IsNullOrWhiteSpace(hint))
        {
            lines.Add(hint);
        }
        lines.Add($"Pipe: {pipe}");
        return string.Join("\n", lines);
    }
}
