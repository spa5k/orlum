// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using System.Runtime.InteropServices;

namespace Lightsmith.Client;

/// <summary>Coarse state of the <c>Lightsmith</c> Windows service.</summary>
public enum ServiceStateKind
{
    NotInstalled,
    Stopped,
    StartPending,
    Running,
    /// <summary>Any other state (stop pending, paused, ...) or the query failed.</summary>
    Other,
}

/// <summary>Result of <see cref="ServiceQuery.QueryService"/>; <see cref="Pid"/> is set only when running.</summary>
public readonly record struct ServiceState(ServiceStateKind Kind, uint Pid = 0);

/// <summary>
/// Read-only queries of the <c>Lightsmith</c> service, mirroring <c>crates/lightsmith-client/src/scm.rs</c>.
/// Needs no elevation (only SC_MANAGER_CONNECT, SERVICE_QUERY_STATUS and SERVICE_QUERY_CONFIG).
/// </summary>
public static class ServiceQuery
{
    /// <summary>Name of the Windows service.</summary>
    public const string ServiceName = "Lightsmith";

    private static IntPtr Open(uint access, out ServiceStateKind failure)
    {
        failure = ServiceStateKind.Other;
        var scm = Native.OpenSCManagerW(null, null, Native.SC_MANAGER_CONNECT);
        if (scm == IntPtr.Zero)
        {
            return IntPtr.Zero;
        }
        try
        {
            var svc = Native.OpenServiceW(scm, ServiceName, access);
            if (svc == IntPtr.Zero && Marshal.GetLastPInvokeError() == Native.ERROR_SERVICE_DOES_NOT_EXIST)
            {
                failure = ServiceStateKind.NotInstalled;
            }
            return svc;
        }
        finally
        {
            Native.CloseServiceHandle(scm);
        }
    }

    /// <summary>Query the service state. Failures map to NotInstalled (service absent) or Other.</summary>
    public static ServiceState QueryService()
    {
        var svc = Open(Native.SERVICE_QUERY_STATUS, out var failure);
        if (svc == IntPtr.Zero)
        {
            return new ServiceState(failure);
        }
        try
        {
            if (!Native.QueryServiceStatusEx(svc, Native.SC_STATUS_PROCESS_INFO, out var st,
                    (uint)Marshal.SizeOf<Native.SERVICE_STATUS_PROCESS>(), out _))
            {
                return new ServiceState(ServiceStateKind.Other);
            }
            return st.dwCurrentState switch
            {
                Native.SERVICE_STOPPED => new ServiceState(ServiceStateKind.Stopped),
                Native.SERVICE_START_PENDING => new ServiceState(ServiceStateKind.StartPending),
                Native.SERVICE_RUNNING when st.dwProcessId != 0 => new ServiceState(ServiceStateKind.Running, st.dwProcessId),
                _ => new ServiceState(ServiceStateKind.Other),
            };
        }
        finally
        {
            Native.CloseServiceHandle(svc);
        }
    }

    /// <summary>The account the service runs as (<c>QueryServiceConfigW</c> start name), e.g. <c>LocalSystem</c>.</summary>
    public static string? ServiceAccount()
    {
        var svc = Open(Native.SERVICE_QUERY_CONFIG, out _);
        if (svc == IntPtr.Zero)
        {
            return null;
        }
        try
        {
            Native.QueryServiceConfigW(svc, IntPtr.Zero, 0, out var needed);
            if (needed == 0)
            {
                return null;
            }
            var buf = Marshal.AllocHGlobal((int)needed);
            try
            {
                if (!Native.QueryServiceConfigW(svc, buf, needed, out _))
                {
                    return null;
                }
                var cfg = Marshal.PtrToStructure<Native.QUERY_SERVICE_CONFIGW>(buf);
                return cfg.lpServiceStartName == IntPtr.Zero ? null : Marshal.PtrToStringUni(cfg.lpServiceStartName);
            }
            finally
            {
                Marshal.FreeHGlobal(buf);
            }
        }
        finally
        {
            Native.CloseServiceHandle(svc);
        }
    }

    /// <summary>Whether an SCM account name denotes LocalSystem.</summary>
    public static bool IsLocalSystemAccount(string account) =>
        account.Equals("LocalSystem", StringComparison.OrdinalIgnoreCase)
        || account.Equals(@".\LocalSystem", StringComparison.OrdinalIgnoreCase)
        || account.Equals(@"NT AUTHORITY\SYSTEM", StringComparison.OrdinalIgnoreCase);

    /// <summary>Hint shown when the daemon pipe is missing (mirrors <c>unavailable_hint</c> in pipe.rs).</summary>
    public static string UnavailableHint(string? instance)
    {
        if (instance is not null)
        {
            return $"start it with `lightsmithd run --instance {instance}`";
        }
        return QueryService().Kind switch
        {
            ServiceStateKind.NotInstalled => "run `lightsmithd install` from an elevated prompt (or `lightsmithd run` for development)",
            ServiceStateKind.Stopped => "run `lightsmithd start` from an elevated prompt",
            ServiceStateKind.StartPending => "the Lightsmith service is starting; retry in a moment",
            _ => "the Lightsmith service is not serving its pipe; check its logs or restart it with `lightsmithd start` from an elevated prompt",
        };
    }
}
