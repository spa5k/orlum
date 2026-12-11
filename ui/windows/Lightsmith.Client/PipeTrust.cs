// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using System.Runtime.InteropServices;
using System.Security.Principal;

namespace Lightsmith.Client;

/// <summary>
/// Client-side verification of the pipe server's identity, ported branch for branch from
/// <c>crates/lightsmith-client/src/trust.rs</c>. The server must run as the client's own user or as
/// LocalSystem. A standard user cannot open a SYSTEM process's token, so in that case the server pid
/// must equal the pid of the running <c>Lightsmith</c> service whose configured account is LocalSystem.
/// </summary>
public static class PipeTrust
{
    /// <summary>
    /// Verify the process serving <paramref name="pipe"/> is trusted. Throws <see cref="LightsmithException"/>
    /// with code <c>permission_denied</c> and reason <c>untrusted_server</c> otherwise, including when the
    /// check cannot be completed. Must run before anything is written to the pipe.
    /// </summary>
    public static void Verify(SafeHandle pipe, string? instance)
    {
        var pid = ServerPid(pipe);
        var server = ProcessUser(pid);

        if (server is not null)
        {
            if (server.IsWellKnown(WellKnownSidType.LocalSystemSid))
            {
                return;
            }
            SecurityIdentifier me;
            try
            {
                me = CurrentUser();
            }
            catch (Exception e)
            {
                throw LightsmithException.Untrusted($"cannot read the current user's token to verify the daemon: {e.Message}");
            }
            if (server.Equals(me))
            {
                return;
            }
            var account = server.Value;
            throw LightsmithException.Untrusted(
                $"the process serving the Lightsmith pipe (pid {pid}) runs as {account}, which is neither LocalSystem nor the current user",
                $"another program is impersonating the Lightsmith daemon as {account}; stop it and start the service with `lightsmithd start` from an elevated prompt");
        }

        // Token unreadable: accept only the SCM's Lightsmith service running as LocalSystem.
        if (instance is not null)
        {
            throw LightsmithException.Untrusted($"cannot verify the account of the test-instance daemon (pid {pid})");
        }
        var svc = ServiceQuery.QueryService();
        if (svc.Kind == ServiceStateKind.Running && svc.Pid == pid)
        {
            var acct = ServiceQuery.ServiceAccount();
            if (acct is null)
            {
                throw LightsmithException.Untrusted("cannot read the Lightsmith service configuration to verify its account");
            }
            if (ServiceQuery.IsLocalSystemAccount(acct))
            {
                return;
            }
            throw LightsmithException.Untrusted($"the Lightsmith service runs as {acct}, not LocalSystem");
        }
        throw LightsmithException.Untrusted(
            $"the process serving the Lightsmith pipe (pid {pid}) is not the Lightsmith service and its account cannot be verified");
    }

    private static uint ServerPid(SafeHandle pipe)
    {
        if (!Native.GetNamedPipeServerProcessId(pipe, out var pid))
        {
            var err = Marshal.GetLastPInvokeError();
            throw LightsmithException.Untrusted($"cannot identify the pipe server process: {Marshal.GetPInvokeErrorMessage(err)}");
        }
        return pid;
    }

    /// <summary>Token user of <paramref name="pid"/>, or null when the process or its token cannot be opened.</summary>
    private static SecurityIdentifier? ProcessUser(uint pid)
    {
        var process = Native.OpenProcess(Native.PROCESS_QUERY_LIMITED_INFORMATION, false, pid);
        if (process == IntPtr.Zero)
        {
            return null;
        }
        try
        {
            if (!Native.OpenProcessToken(process, Native.TOKEN_QUERY, out var token))
            {
                return null;
            }
            try
            {
                return TokenUser(token);
            }
            catch
            {
                return null;
            }
            finally
            {
                Native.CloseHandle(token);
            }
        }
        finally
        {
            Native.CloseHandle(process);
        }
    }

    private static SecurityIdentifier CurrentUser()
    {
        // The pseudo handle from GetCurrentProcess needs no closing.
        if (!Native.OpenProcessToken(Native.GetCurrentProcess(), Native.TOKEN_QUERY, out var token))
        {
            throw new InvalidOperationException(Marshal.GetPInvokeErrorMessage(Marshal.GetLastPInvokeError()));
        }
        try
        {
            return TokenUser(token);
        }
        finally
        {
            Native.CloseHandle(token);
        }
    }

    private static SecurityIdentifier TokenUser(IntPtr token)
    {
        // Size query; fails with ERROR_INSUFFICIENT_BUFFER, which is expected.
        Native.GetTokenInformation(token, Native.TokenUser, IntPtr.Zero, 0, out var len);
        if (len == 0)
        {
            throw new InvalidOperationException(Marshal.GetPInvokeErrorMessage(Marshal.GetLastPInvokeError()));
        }
        var buf = Marshal.AllocHGlobal((int)len);
        try
        {
            if (!Native.GetTokenInformation(token, Native.TokenUser, buf, len, out _))
            {
                throw new InvalidOperationException(Marshal.GetPInvokeErrorMessage(Marshal.GetLastPInvokeError()));
            }
            var user = Marshal.PtrToStructure<Native.SID_AND_ATTRIBUTES>(buf);
            // Copies the SID out of the buffer, so it stays valid after FreeHGlobal.
            return new SecurityIdentifier(user.Sid);
        }
        finally
        {
            Marshal.FreeHGlobal(buf);
        }
    }
}
