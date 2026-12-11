// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using System.ComponentModel;
using Lightsmith.App.ViewModels;
using Lightsmith.Client;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Navigation;

namespace Lightsmith.App.Views;

/// <summary>Effects page (task 4.4): effect list, generated parameter editor, target selector, and Apply.</summary>
public sealed partial class EffectsPage : Page
{
    private bool _syncingSelection;
    private string? _loadedEffectId;

    public EffectsPage()
    {
        InitializeComponent();
        ViewModel.PropertyChanged += OnViewModelPropertyChanged;
    }

    public EffectsViewModel ViewModel { get; } = new();

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        ViewModel.Activate();
        SyncSelectedEffectToUi();
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        base.OnNavigatedFrom(e);
        ViewModel.Deactivate();
    }

    private void OnViewModelPropertyChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName == nameof(EffectsViewModel.SelectedEffect))
        {
            SyncSelectedEffectToUi();
        }
    }

    private void SyncSelectedEffectToUi()
    {
        var effect = ViewModel.SelectedEffect;
        _syncingSelection = true;
        try
        {
            if (!ReferenceEquals(EffectsListView.SelectedItem, effect))
            {
                EffectsListView.SelectedItem = effect;
            }
        }
        finally
        {
            _syncingSelection = false;
        }

        if (effect is null)
        {
            _loadedEffectId = null;
            return;
        }

        if (!string.Equals(_loadedEffectId, effect.Id, StringComparison.Ordinal))
        {
            _loadedEffectId = effect.Id;
            EffectParamEditor.SetSpecs(effect.Params);
        }
    }

    private void OnEffectSelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (_syncingSelection)
        {
            return;
        }
        if (EffectsListView.SelectedItem is EffectInfo effect)
        {
            ViewModel.SelectedEffect = effect;
        }
    }

    private async void OnApplyClick(object sender, RoutedEventArgs e)
    {
        var values = EffectParamEditor.GetValues();
        await ViewModel.ApplyAsync(values);
    }
}
