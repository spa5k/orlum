// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Services;
using Orlum.Client;

namespace Orlum.App.Tests.Core;

public sealed class ServiceProblemTests
{
    [Fact]
    public void NoErrorYet_IsConnecting()
    {
        var p = ServiceProblem.Describe(null, null, null, null);
        Assert.Equal(ServiceProblemKind.Connecting, p.Kind);
        Assert.True(p.IsWaiting);
        Assert.Null(p.ActionLabel);
    }

    [Theory]
    [InlineData(ServiceStateKind.NotInstalled, ServiceProblemKind.NotInstalled, ServiceProblemAction.GetOrlum, false)]
    [InlineData(ServiceStateKind.Stopped, ServiceProblemKind.Stopped, ServiceProblemAction.StartService, false)]
    [InlineData(ServiceStateKind.StartPending, ServiceProblemKind.Starting, ServiceProblemAction.None, true)]
    [InlineData(ServiceStateKind.Running, ServiceProblemKind.NotResponding, ServiceProblemAction.RestartService, false)]
    [InlineData(ServiceStateKind.Other, ServiceProblemKind.Other, ServiceProblemAction.RestartService, false)]
    public void InstalledService_FollowsItsState(ServiceStateKind state, ServiceProblemKind kind, ServiceProblemAction action, bool waiting)
    {
        var p = ServiceProblem.Describe(ErrorCodes.DaemonUnavailable, null, null, state);
        Assert.Equal(kind, p.Kind);
        Assert.Equal(action, p.Action);
        Assert.Equal(waiting, p.IsWaiting);
    }

    [Fact]
    public void Stopped_SaysOrlumIsNotRunningAndWhatToPress()
    {
        var p = ServiceProblem.Describe(ErrorCodes.DaemonUnavailable, null, null, ServiceStateKind.Stopped);
        Assert.Equal("Orlum isn't running", p.Title);
        Assert.Contains("Start Orlum", p.Message, StringComparison.Ordinal);
        Assert.Equal("Start Orlum", p.ActionLabel);
    }

    [Fact]
    public void UnknownServiceState_StillOffersARestart()
    {
        var p = ServiceProblem.Describe(ErrorCodes.DaemonUnavailable, null, null, null);
        Assert.Equal(ServiceProblemAction.RestartService, p.Action);
        Assert.Equal("Restart Orlum", p.ActionLabel);
    }

    [Fact]
    public void Untrusted_BeatsEverythingElse()
    {
        var p = ServiceProblem.Describe(ErrorCodes.PermissionDenied, ErrorReasons.UntrustedServer, "kit", ServiceStateKind.Running);
        Assert.Equal(ServiceProblemKind.Untrusted, p.Kind);
        Assert.False(p.IsWaiting);
    }

    [Fact]
    public void OtherPermissionDenied_IsNoAccess()
    {
        var p = ServiceProblem.Describe(ErrorCodes.PermissionDenied, null, null, ServiceStateKind.Running);
        Assert.Equal(ServiceProblemKind.NoAccess, p.Kind);
        Assert.Equal(ServiceProblemAction.None, p.Action);
    }

    [Fact]
    public void ProtocolMismatch_AsksForAnUpdate()
    {
        var p = ServiceProblem.Describe(ErrorCodes.Unsupported, ServiceProblem.ProtocolVersionReason, null, ServiceStateKind.Running);
        Assert.Equal(ServiceProblemKind.DifferentVersion, p.Kind);
        Assert.Equal("Get the latest Orlum", p.ActionLabel);
    }

    [Fact]
    public void Busy_Waits()
    {
        var p = ServiceProblem.Describe(ErrorCodes.DaemonUnavailable, ErrorReasons.Busy, null, ServiceStateKind.Running);
        Assert.Equal(ServiceProblemKind.Busy, p.Kind);
        Assert.True(p.IsWaiting);
    }

    [Fact]
    public void Timeout_IsNotResponding()
    {
        var p = ServiceProblem.Describe(ErrorCodes.DaemonUnavailable, ErrorReasons.Timeout, null, ServiceStateKind.Running);
        Assert.Equal(ServiceProblemKind.NotResponding, p.Kind);
    }

    [Fact]
    public void TestInstance_NeverOffersToStartTheRealService()
    {
        var p = ServiceProblem.Describe(ErrorCodes.DaemonUnavailable, null, "kit-1", ServiceStateKind.Stopped);
        Assert.Equal(ServiceProblemKind.TestServiceMissing, p.Kind);
        Assert.Equal(ServiceProblemAction.None, p.Action);
        Assert.Contains("kit-1", p.Message, StringComparison.Ordinal);
    }

    [Fact]
    public void OtherErrors_HaveAPlainFallback()
    {
        var p = ServiceProblem.Describe(ErrorCodes.Internal, null, null, ServiceStateKind.Running);
        Assert.Equal(ServiceProblemKind.Other, p.Kind);
    }

    [Theory]
    [InlineData(null, null, null)]
    [InlineData(ErrorCodes.DaemonUnavailable, null, ServiceStateKind.Stopped)]
    [InlineData(ErrorCodes.DaemonUnavailable, null, ServiceStateKind.NotInstalled)]
    [InlineData(ErrorCodes.PermissionDenied, ErrorReasons.UntrustedServer, null)]
    [InlineData(ErrorCodes.Unsupported, ServiceProblem.ProtocolVersionReason, null)]
    public void PlainWords_NoCodesInTheTitleOrMessage(string? code, string? reason, ServiceStateKind? state)
    {
        var p = ServiceProblem.Describe(code, reason, null, state);
        foreach (var text in new[] { p.Title, p.Message })
        {
            Assert.DoesNotContain("_", text, StringComparison.Ordinal);
            Assert.DoesNotContain("daemon", text, StringComparison.OrdinalIgnoreCase);
            Assert.DoesNotContain("pipe", text, StringComparison.OrdinalIgnoreCase);
            Assert.DoesNotContain("`", text, StringComparison.Ordinal);
        }
    }

    [Fact]
    public void Details_CarryTheTechnicalText()
    {
        var d = ServiceProblem.Details(ErrorCodes.DaemonUnavailable, "x", "no pipe", "start it", @"\\.\pipe\orlum");
        Assert.Equal("daemon_unavailable (x)\nno pipe\nstart it\nPipe: \\\\.\\pipe\\orlum", d);
        Assert.Equal("Pipe: p", ServiceProblem.Details(null, null, null, null, "p"));
    }
}
