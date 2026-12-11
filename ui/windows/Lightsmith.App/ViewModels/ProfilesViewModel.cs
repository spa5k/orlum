// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using System.Collections.ObjectModel;
using System.Collections.Specialized;
using System.ComponentModel;
using System.Globalization;
using CommunityToolkit.Mvvm.ComponentModel;
using Lightsmith.App.Services;
using Lightsmith.Client;
using Microsoft.UI.Xaml.Controls;

namespace Lightsmith.App.ViewModels;

/// <summary>Observable row model for one profile on <see cref="Views.ProfilesPage"/>.</summary>
public sealed partial class ProfileListItem : ObservableObject
{
    public ProfileListItem(ProfileSummary summary, bool isActive)
    {
        Summary = summary;
        IsActive = isActive;
        ModifiedText = FormatTimestamp(summary.Modified);
        MetaText = BuildMetaText(ModifiedText, summary.DeviceCount);
    }

    public ProfileSummary Summary { get; }

    public string Name => Summary.Name;

    public string ModifiedText { get; }

    public string MetaText { get; }

    public bool IsInvalid => Summary.Valid == false;

    public bool CanLoad => !IsInvalid && !IsBusy;

    public string? ErrorText => Summary.Error;

    public bool HasErrorText => IsInvalid && !string.IsNullOrWhiteSpace(Summary.Error);

    [ObservableProperty]
    public partial bool IsActive { get; set; }

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(CanLoad))]
    public partial bool IsBusy { get; set; }

    public static string FormatTimestamp(string? raw)
    {
        if (string.IsNullOrWhiteSpace(raw))
        {
            return "Unknown date";
        }
        return DateTimeOffset.TryParse(raw, CultureInfo.InvariantCulture, DateTimeStyles.RoundtripKind, out var dto)
            ? dto.ToLocalTime().ToString("g", CultureInfo.CurrentCulture)
            : raw;
    }

    private static string BuildMetaText(string modifiedText, int? deviceCount)
    {
        if (deviceCount is not { } count)
        {
            return $"Modified {modifiedText}";
        }
        var countText = count == 1 ? "1 device" : $"{count} devices";
        return $"{countText} · Modified {modifiedText}";
    }
}

/// <summary>Profiles page view model (task 4.5): lists, loads, saves (with overwrite confirmation), and deletes profiles.</summary>
public sealed partial class ProfilesViewModel : ViewModelBase
{
    public ProfilesViewModel()
    {
        Store.Profiles.CollectionChanged += OnProfilesCollectionChanged;
        Store.PropertyChanged += OnStorePropertyChanged;
        SyncProfiles();
    }

    public ObservableCollection<ProfileListItem> Items { get; } = [];

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(CanSave))]
    public partial string SaveName { get; set; } = "";

    [ObservableProperty]
    public partial string? SaveValidationError { get; private set; }

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(CanSave))]
    public partial bool IsSaving { get; private set; }

    [ObservableProperty]
    public partial bool HasProfiles { get; private set; }

    [ObservableProperty]
    public partial bool ShowEmpty { get; private set; }

    [ObservableProperty]
    public partial string ProfileCountText { get; private set; } = "";

    [ObservableProperty]
    public partial bool IsInfoOpen { get; set; }

    [ObservableProperty]
    public partial InfoBarSeverity InfoSeverity { get; private set; } = InfoBarSeverity.Informational;

    [ObservableProperty]
    public partial string InfoTitle { get; private set; } = "";

    [ObservableProperty]
    public partial string InfoMessage { get; private set; } = "";

    public bool CanSave => !IsSaving && ValidateProfileName(SaveName.Trim()) is null;

    partial void OnSaveNameChanged(string value)
    {
        var trimmed = value.Trim();
        SaveValidationError = trimmed.Length == 0 ? null : ValidateProfileName(trimmed);
    }

    /// <summary>
    /// Validates a profile name: 1–64 characters from <c>a-z</c>, <c>0-9</c>, <c>-</c>, <c>_</c>,
    /// starting with a letter or digit. Returns null when valid, else an explanation.
    /// </summary>
    public static string? ValidateProfileName(string name)
    {
        if (name.Length == 0)
        {
            return "Enter a profile name.";
        }
        if (name.Length > 64)
        {
            return "Profile name must be at most 64 characters.";
        }
        var first = name[0];
        if (!IsLowerAlphaNum(first))
        {
            return "Profile name must start with a lowercase letter (a–z) or digit (0–9).";
        }
        for (var i = 1; i < name.Length; i++)
        {
            var ch = name[i];
            if (!IsLowerAlphaNum(ch) && ch is not ('-' or '_'))
            {
                return "Use only lowercase letters (a–z), digits (0–9), '-' and '_'.";
            }
        }
        return null;
    }

    private static bool IsLowerAlphaNum(char ch) =>
        (ch is >= 'a' and <= 'z') || (ch is >= '0' and <= '9');

    public async Task SaveProfileAsync(Func<string, Task<bool>> confirmOverwriteAsync)
    {
        if (IsSaving)
        {
            return;
        }
        var name = SaveName.Trim();
        var validation = ValidateProfileName(name);
        if (validation is not null)
        {
            SaveValidationError = validation;
            return;
        }

        IsSaving = true;
        try
        {
            ProfilesSaveResult saved;
            try
            {
                saved = await Connection.RequireClient().SaveProfileAsync(name, overwrite: false);
            }
            catch (LightsmithException e) when (e.Code == ErrorCodes.AlreadyExists)
            {
                if (!await confirmOverwriteAsync(name))
                {
                    return;
                }
                saved = await Connection.RequireClient().SaveProfileAsync(name, overwrite: true);
            }

            SaveName = "";
            SaveValidationError = null;
            await Store.RefreshProfilesAsync();
            ShowNotice(InfoBarSeverity.Success,
                saved.Overwritten ? "Profile overwritten" : "Profile saved",
                saved.Overwritten
                    ? $"Updated profile \"{saved.Name}\" with the current lighting."
                    : $"Saved current lighting as profile \"{saved.Name}\".");
        }
        catch (LightsmithException e)
        {
            ShowException($"Could not save profile \"{name}\"", e);
        }
        catch (Exception e)
        {
            ShowNotice(InfoBarSeverity.Error, $"Could not save profile \"{name}\"", e.Message);
        }
        finally
        {
            IsSaving = false;
        }
    }

    public async Task LoadProfileAsync(ProfileListItem item)
    {
        if (item.IsBusy || item.IsInvalid)
        {
            return;
        }
        item.IsBusy = true;
        try
        {
            var result = await Connection.RequireClient().LoadProfileAsync(item.Name);
            await Store.RefreshProfilesAsync();
            ShowLoadOutcomes(item.Name, result);
        }
        catch (LightsmithException e)
        {
            ShowException($"Could not load profile \"{item.Name}\"", e);
        }
        catch (Exception e)
        {
            ShowNotice(InfoBarSeverity.Error, $"Could not load profile \"{item.Name}\"", e.Message);
        }
        finally
        {
            item.IsBusy = false;
        }
    }

    public async Task DeleteProfileAsync(ProfileListItem item)
    {
        if (item.IsBusy)
        {
            return;
        }
        item.IsBusy = true;
        try
        {
            await Connection.RequireClient().DeleteProfileAsync(item.Name);
            await Store.RefreshProfilesAsync();
            ShowNotice(InfoBarSeverity.Informational, "Profile deleted", $"Deleted profile \"{item.Name}\".");
        }
        catch (LightsmithException e)
        {
            ShowException($"Could not delete profile \"{item.Name}\"", e);
        }
        catch (Exception e)
        {
            ShowNotice(InfoBarSeverity.Error, $"Could not delete profile \"{item.Name}\"", e.Message);
        }
        finally
        {
            item.IsBusy = false;
        }
    }

    private void ShowLoadOutcomes(string profileName, MutationResult result)
    {
        if (result.Devices.Count == 0)
        {
            ShowNotice(InfoBarSeverity.Informational, $"Loaded profile \"{profileName}\"", "No devices were listed in this profile.");
            return;
        }

        var applied = 0;
        var deferred = 0;
        var skipped = new List<string>();
        var absent = new List<string>();
        var failed = new List<string>();

        foreach (var d in result.Devices)
        {
            var label = Store.FindDevice(d.Id)?.Name ?? d.Id;
            switch (d.Outcome)
            {
                case Outcome.Applied:
                    applied++;
                    break;
                case Outcome.Deferred:
                    deferred++;
                    break;
                case Outcome.Skipped:
                    skipped.Add(FormatOutcomeDetail(label, d));
                    break;
                case Outcome.Absent:
                    absent.Add(label);
                    break;
                case Outcome.Failed:
                    failed.Add(FormatOutcomeDetail(label, d));
                    break;
            }
        }

        var parts = new List<string>();
        if (applied > 0)
        {
            parts.Add($"{applied} applied");
        }
        if (deferred > 0)
        {
            parts.Add($"{deferred} deferred");
        }
        if (absent.Count > 0)
        {
            parts.Add($"{absent.Count} absent ({string.Join(", ", absent)})");
        }
        if (skipped.Count > 0)
        {
            parts.Add($"{skipped.Count} skipped ({string.Join(", ", skipped)})");
        }
        if (failed.Count > 0)
        {
            parts.Add($"{failed.Count} failed ({string.Join("; ", failed)})");
        }

        var severity = failed.Count > 0 && !result.AnySucceeded
            ? InfoBarSeverity.Error
            : (failed.Count > 0 || absent.Count > 0 || skipped.Count > 0)
                ? InfoBarSeverity.Warning
                : InfoBarSeverity.Success;
        var title = severity == InfoBarSeverity.Success
            ? $"Loaded profile \"{profileName}\""
            : $"Loaded profile \"{profileName}\" with notices";

        ShowNotice(severity, title, string.Join(" · ", parts));
    }

    private static string FormatOutcomeDetail(string label, DeviceOutcome d)
    {
        var detail = !string.IsNullOrWhiteSpace(d.Message) ? d.Message : d.Code;
        return string.IsNullOrWhiteSpace(detail) ? label : $"{label}: {detail}";
    }

    private void OnProfilesCollectionChanged(object? sender, NotifyCollectionChangedEventArgs e) => SyncProfiles();

    private void OnStorePropertyChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName == nameof(LightingStore.ActiveProfile))
        {
            UpdateActiveMarkers();
        }
        else if (e.PropertyName is nameof(LightingStore.IsLoading) or nameof(LightingStore.IsLoaded))
        {
            SyncEmptyState();
        }
    }

    private void SyncProfiles()
    {
        var active = Store.ActiveProfile;
        Items.Clear();
        foreach (var profile in Store.Profiles)
        {
            Items.Add(new ProfileListItem(profile, IsMatchingProfile(profile.Name, active)));
        }
        SyncEmptyState();
    }

    private void UpdateActiveMarkers()
    {
        var active = Store.ActiveProfile;
        foreach (var item in Items)
        {
            item.IsActive = IsMatchingProfile(item.Name, active);
        }
    }

    private void SyncEmptyState()
    {
        HasProfiles = Items.Count > 0;
        ShowEmpty = !HasProfiles && !Store.IsLoading;
        ProfileCountText = Items.Count switch
        {
            0 => "No profiles",
            1 => "1 profile",
            _ => $"{Items.Count} profiles",
        };
    }

    private static bool IsMatchingProfile(string name, string? active) =>
        !string.IsNullOrEmpty(active) && string.Equals(name, active, StringComparison.OrdinalIgnoreCase);

    private void ShowException(string title, LightsmithException e)
    {
        var msg = string.IsNullOrWhiteSpace(e.Hint) ? e.Message : $"{e.Message}\n{e.Hint}";
        ShowNotice(InfoBarSeverity.Error, title, msg);
    }

    private void ShowNotice(InfoBarSeverity severity, string title, string message)
    {
        InfoSeverity = severity;
        InfoTitle = title;
        InfoMessage = message;
        IsInfoOpen = true;
    }
}
