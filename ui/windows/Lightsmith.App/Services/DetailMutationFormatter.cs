// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Lightsmith.Client;
using Microsoft.UI.Xaml.Controls;

namespace Lightsmith.App.Services;

/// <summary>Formats <see cref="MutationResult"/> and <see cref="LightsmithException"/> for page <see cref="InfoBar"/>s.</summary>
public static class DetailMutationFormatter
{
    public static (InfoBarSeverity Severity, string Title, string Message) FormatMutation(
        MutationResult result,
        LightingStore store,
        string actionLabel)
    {
        var applied = 0;
        var deferred = 0;
        var skipped = new List<DeviceOutcome>();
        var failed = new List<DeviceOutcome>();

        foreach (var d in result.Devices)
        {
            switch (d.Outcome)
            {
                case Outcome.Applied:
                    applied++;
                    break;
                case Outcome.Deferred:
                    deferred++;
                    break;
                case Outcome.Skipped:
                    skipped.Add(d);
                    break;
                case Outcome.Failed:
                    failed.Add(d);
                    break;
            }
        }

        var summaryParts = new List<string>();
        if (applied > 0)
        {
            summaryParts.Add(applied == 1 ? "Applied to 1 device" : $"Applied to {applied} devices");
        }
        if (deferred > 0)
        {
            summaryParts.Add(deferred == 1 ? "1 device deferred" : $"{deferred} devices deferred");
        }
        if (skipped.Count > 0)
        {
            summaryParts.Add(skipped.Count == 1 ? "1 device skipped" : $"{skipped.Count} devices skipped");
        }
        if (failed.Count > 0)
        {
            summaryParts.Add(failed.Count == 1 ? "1 device failed" : $"{failed.Count} devices failed");
        }

        var lines = new List<string>();
        if (summaryParts.Count > 0)
        {
            lines.Add(string.Join(", ", summaryParts) + ".");
        }
        else
        {
            lines.Add("No devices were changed.");
        }

        foreach (var f in failed)
        {
            var name = store.FindDevice(f.Id)?.Name ?? f.Id;
            var detail = FormatOutcomeDetail(f, "failed");
            lines.Add($"Failed — {name}: {detail}");
        }
        foreach (var s in skipped)
        {
            var name = store.FindDevice(s.Id)?.Name ?? s.Id;
            var detail = FormatOutcomeDetail(s, "skipped");
            lines.Add($"Skipped — {name}: {detail}");
        }

        var message = string.Join(Environment.NewLine, lines);

        if (failed.Count > 0 && !result.AnySucceeded)
        {
            return (InfoBarSeverity.Error, $"{actionLabel} failed", message);
        }
        if (failed.Count > 0 || skipped.Count > 0)
        {
            return (InfoBarSeverity.Warning, $"{actionLabel} completed with issues", message);
        }
        if (deferred > 0 && applied == 0)
        {
            return (InfoBarSeverity.Informational, $"{actionLabel} deferred", message);
        }
        return (InfoBarSeverity.Success, actionLabel, message);
    }

    public static (InfoBarSeverity Severity, string Title, string Message) FormatException(
        LightsmithException ex,
        string actionLabel)
    {
        var message = string.IsNullOrWhiteSpace(ex.Hint)
            ? ex.Message
            : $"{ex.Message}{Environment.NewLine}{ex.Hint}";
        return (InfoBarSeverity.Error, $"{actionLabel} failed ({ex.Code})", message);
    }

    private static string FormatOutcomeDetail(DeviceOutcome outcome, string fallback)
    {
        if (!string.IsNullOrWhiteSpace(outcome.Code) && !string.IsNullOrWhiteSpace(outcome.Message))
        {
            return $"{outcome.Message} ({outcome.Code})";
        }
        if (!string.IsNullOrWhiteSpace(outcome.Message))
        {
            return outcome.Message;
        }
        if (!string.IsNullOrWhiteSpace(outcome.Code))
        {
            return outcome.Code;
        }
        return fallback;
    }
}
