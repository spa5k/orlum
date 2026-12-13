// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
namespace Orlum.Client;

/// <summary>Pipe-name derivation, mirroring <c>crates/orlum-client/src/pipe_name.rs</c>.</summary>
public static class PipeName
{
    /// <summary>Base pipe name used by the service and <c>orlumd run</c>.</summary>
    public const string BaseName = @"\\.\pipe\orlum";

    /// <summary>Environment variable selecting a test instance.</summary>
    public const string InstanceEnv = "ORLUM_INSTANCE";

    /// <summary><c>\\.\pipe\orlum</c>, or <c>\\.\pipe\orlum-&lt;instance&gt;</c> for a test instance.</summary>
    public static string For(string? instance) => instance is null ? BaseName : $"{BaseName}-{instance}";

    /// <summary>Instance names must match <c>[a-z0-9-]{1,32}</c>.</summary>
    public static void ValidateInstance(string instance)
    {
        var ok = instance.Length is >= 1 and <= 32
            && instance.All(c => c is (>= 'a' and <= 'z') or (>= '0' and <= '9') or '-');
        if (!ok)
        {
            throw new OrlumException(ErrorCodes.Usage,
                $"invalid instance name \"{instance}\": must match [a-z0-9-]{{1,32}}");
        }
    }

    /// <summary>Read and validate <c>ORLUM_INSTANCE</c>. Unset or empty means no instance.</summary>
    public static string? InstanceFromEnvironment()
    {
        var v = Environment.GetEnvironmentVariable(InstanceEnv);
        if (string.IsNullOrEmpty(v))
        {
            return null;
        }
        ValidateInstance(v);
        return v;
    }
}
