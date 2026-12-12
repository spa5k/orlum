// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
namespace Lightsmith.Client;

/// <summary>Stable snake_case error codes (<c>error.data.code</c>), as in <c>openspec/config.yaml</c>.</summary>
public static class ErrorCodes
{
    public const string Internal = "internal";
    public const string InvalidParams = "invalid_params";
    public const string Usage = "usage";
    public const string NotFound = "not_found";
    public const string DaemonUnavailable = "daemon_unavailable";
    public const string PermissionDenied = "permission_denied";
    public const string DeviceIo = "device_io";
    public const string OwnershipConflict = "ownership_conflict";
    public const string Unsupported = "unsupported";
    public const string AlreadyExists = "already_exists";
    public const string RateLimited = "rate_limited";
}

/// <summary>Well-known <c>error.data.reason</c> values the UI may want to special-case.</summary>
public static class ErrorReasons
{
    public const string UntrustedServer = "untrusted_server";
    public const string Timeout = "timeout";
    public const string Busy = "busy";
    public const string FrameTooLarge = "frame_too_large";
    public const string ReadOnly = "read_only";
    public const string OutOfRange = "out_of_range";
    public const string UnknownProperty = "unknown_property";
    public const string NotElevated = "not_elevated";
}

/// <summary>
/// A Lightsmith error: either returned by the daemon (built from JSON-RPC <c>error.data</c>) or raised
/// locally by the client (connection failures, trust check, timeouts).
/// </summary>
public sealed class LightsmithException : Exception
{
    public LightsmithException(string code, string message, string? reason = null, string? hint = null, Exception? inner = null)
        : base(message, inner)
    {
        Code = code;
        Reason = reason;
        Hint = hint;
    }

    /// <summary>One of <see cref="ErrorCodes"/> (unknown codes from newer daemons are passed through).</summary>
    public string Code { get; }

    /// <summary>Optional machine-readable detail, e.g. <see cref="ErrorReasons.UntrustedServer"/>.</summary>
    public string? Reason { get; }

    /// <summary>Optional human-readable suggestion of what to do next.</summary>
    public string? Hint { get; }

    public bool IsDaemonUnavailable => Code == ErrorCodes.DaemonUnavailable;
    public bool IsUntrustedServer => Code == ErrorCodes.PermissionDenied && Reason == ErrorReasons.UntrustedServer;

    internal static LightsmithException Unavailable(string message, string? reason = null, string? hint = null, Exception? inner = null)
        => new(ErrorCodes.DaemonUnavailable, message, reason, hint, inner);

    internal static LightsmithException Untrusted(string message, string? hint = null)
        => new(ErrorCodes.PermissionDenied, message, ErrorReasons.UntrustedServer, hint);

    public override string ToString() => Hint is null ? $"{Code}: {Message}" : $"{Code}: {Message} ({Hint})";
}
