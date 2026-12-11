// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using System.Collections.ObjectModel;
using System.Collections.Specialized;
using System.ComponentModel;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using Lightsmith.App.Converters;
using Lightsmith.App.Services;
using Lightsmith.Client;
using Microsoft.UI.Xaml.Controls;

namespace Lightsmith.App.ViewModels;

/// <summary>One target option in the Effects page selector ComboBox.</summary>
public sealed record EffectTargetItem(string Selector, string Label)
{
    public override string ToString() => Label;
}

/// <summary>Effects page view model (task 4.4): binds to <see cref="LightingStore.Effects"/>.</summary>
public sealed partial class EffectsViewModel : ViewModelBase
{
    private bool _active;

    public ObservableCollection<EffectInfo> Effects => Store.Effects;

    public ObservableCollection<EffectTargetItem> Targets { get; } = [];

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasSelectedEffect), nameof(SelectedEffectName), nameof(SelectedEffectDescription), nameof(SelectedEffectAnimated), nameof(CanApply))]
    public partial EffectInfo? SelectedEffect { get; set; }

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(CanApply))]
    public partial int SelectedTargetIndex { get; set; } = -1;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(BrightnessLabel))]
    public partial bool UseBrightness { get; set; }

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(BrightnessLabel))]
    public partial double BrightnessPercent { get; set; } = 100;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(CanApply))]
    public partial bool IsApplying { get; set; }

    [ObservableProperty]
    public partial bool IsLoadingEffects { get; private set; }

    [ObservableProperty]
    public partial bool IsEmpty { get; private set; }

    [ObservableProperty]
    public partial bool HasEffects { get; private set; }

    // InfoBar state
    [ObservableProperty]
    public partial bool InfoBarOpen { get; set; }

    [ObservableProperty]
    public partial InfoBarSeverity InfoBarSeverity { get; private set; } = InfoBarSeverity.Informational;

    [ObservableProperty]
    public partial string InfoBarTitle { get; private set; } = "";

    [ObservableProperty]
    public partial string InfoBarMessage { get; private set; } = "";

    public bool HasSelectedEffect => SelectedEffect is not null;

    public string SelectedEffectName => SelectedEffect?.Name ?? "";

    public string SelectedEffectDescription => SelectedEffect?.Description ?? "";

    public bool SelectedEffectAnimated => SelectedEffect?.Animated ?? false;

    public string BrightnessLabel => UseBrightness
        ? $"{Math.Round(BrightnessPercent)} %"
        : "Keep current";

    public EffectTargetItem? SelectedTarget =>
        SelectedTargetIndex >= 0 && SelectedTargetIndex < Targets.Count
            ? Targets[SelectedTargetIndex]
            : null;

    public bool CanApply => !IsApplying && SelectedEffect is not null && SelectedTarget is not null;

    public void Activate()
    {
        if (!_active)
        {
            _active = true;
            Store.PropertyChanged += OnStorePropertyChanged;
            Store.Effects.CollectionChanged += OnEffectsChanged;
            Store.Devices.CollectionChanged += OnDevicesChanged;
            Store.Refreshed += OnStoreRefreshed;
        }

        RebuildTargets();
        SyncState();
    }

    public void Deactivate()
    {
        if (!_active)
        {
            return;
        }
        _active = false;
        Store.PropertyChanged -= OnStorePropertyChanged;
        Store.Effects.CollectionChanged -= OnEffectsChanged;
        Store.Devices.CollectionChanged -= OnDevicesChanged;
        Store.Refreshed -= OnStoreRefreshed;
    }

    public async Task ApplyAsync(IReadOnlyDictionary<string, object?> parameters)
    {
        var effect = SelectedEffect;
        var target = SelectedTarget;
        if (effect is null || target is null)
        {
            return;
        }

        IsApplying = true;
        try
        {
            float? brightness = UseBrightness
                ? (float)Math.Clamp(BrightnessPercent / 100.0, 0.0, 1.0)
                : null;
            var result = await Connection.RequireClient().SetEffectAsync(
                target.Selector,
                effect.Id,
                parameters,
                brightness);

            var (severity, title, message) = DetailMutationFormatter.FormatMutation(
                result,
                Store,
                $"Effect \"{effect.Name}\"");
            ShowInfo(severity, title, message);
        }
        catch (LightsmithException ex)
        {
            var (severity, title, message) = DetailMutationFormatter.FormatException(
                ex,
                $"Effect \"{effect.Name}\"");
            ShowInfo(severity, title, message);
        }
        catch (Exception ex)
        {
            ShowInfo(InfoBarSeverity.Error, $"Effect \"{effect.Name}\" failed", ex.Message);
        }
        finally
        {
            IsApplying = false;
        }
    }

    [RelayCommand]
    private async Task RefreshAsync()
    {
        await Store.RefreshAsync();
        RebuildTargets();
        SyncState();
    }

    private void OnStorePropertyChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName is nameof(LightingStore.IsLoading) or nameof(LightingStore.IsLoaded))
        {
            SyncState();
        }
    }

    private void OnEffectsChanged(object? sender, NotifyCollectionChangedEventArgs e) => SyncState();

    private void OnDevicesChanged(object? sender, NotifyCollectionChangedEventArgs e) => RebuildTargets();

    private void OnStoreRefreshed(object? sender, EventArgs e)
    {
        RebuildTargets();
        SyncState();
    }

    private void SyncState()
    {
        var count = Store.Effects.Count;
        HasEffects = count > 0;
        IsLoadingEffects = Store.IsLoading && count == 0;
        IsEmpty = !Store.IsLoading && count == 0;

        if (count == 0)
        {
            SelectedEffect = null;
            return;
        }

        if (SelectedEffect is null)
        {
            SelectedEffect = Store.Effects[0];
        }
        else
        {
            var match = Store.Effects.FirstOrDefault(e => e.Id == SelectedEffect.Id);
            SelectedEffect = match ?? Store.Effects[0];
        }
    }

    private void RebuildTargets()
    {
        var previousSelector = SelectedTarget?.Selector;

        Targets.Clear();
        Targets.Add(new EffectTargetItem("all", "All devices"));

        var seenKinds = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        foreach (var dev in Store.Devices)
        {
            if (!string.IsNullOrWhiteSpace(dev.Kind) && seenKinds.Add(dev.Kind))
            {
                var kindText = DeviceKindToTextConverter.Text(dev.Kind);
                Targets.Add(new EffectTargetItem($"kind:{dev.Kind}", $"Kind: {kindText}"));
            }
        }

        var nameCounts = Store.Devices
            .GroupBy(d => d.Name, StringComparer.OrdinalIgnoreCase)
            .ToDictionary(g => g.Key, g => g.Count(), StringComparer.OrdinalIgnoreCase);

        foreach (var dev in Store.Devices)
        {
            var label = nameCounts.TryGetValue(dev.Name, out var c) && c > 1
                ? $"{dev.Name} ({dev.Id})"
                : dev.Name;
            Targets.Add(new EffectTargetItem(dev.Id, label));
        }

        var restored = previousSelector is not null
            ? IndexOfSelector(previousSelector)
            : -1;
        SelectedTargetIndex = restored >= 0 ? restored : (Targets.Count > 0 ? 0 : -1);
    }

    private int IndexOfSelector(string selector)
    {
        for (var i = 0; i < Targets.Count; i++)
        {
            if (string.Equals(Targets[i].Selector, selector, StringComparison.Ordinal))
            {
                return i;
            }
        }
        return -1;
    }

    private void ShowInfo(InfoBarSeverity severity, string title, string message)
    {
        InfoBarSeverity = severity;
        InfoBarTitle = title;
        InfoBarMessage = message;
        InfoBarOpen = true;
    }
}
