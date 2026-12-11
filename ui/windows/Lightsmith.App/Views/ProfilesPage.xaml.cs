// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Lightsmith.App.ViewModels;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Navigation;
using Windows.System;

namespace Lightsmith.App.Views;

/// <summary>Profiles page (task 4.5): list, load, save with overwrite confirmation, delete with confirmation.</summary>
public sealed partial class ProfilesPage : Page
{
    private bool _dialogOpen;

    public ProfilesPage() => InitializeComponent();

    public ProfilesViewModel ViewModel { get; } = new();

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        _ = ViewModel.Store.RefreshProfilesAsync();
    }

    private async void OnSaveClick(object sender, RoutedEventArgs e) =>
        await ViewModel.SaveProfileAsync(ConfirmOverwriteAsync);

    private async void OnSaveNameKeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key == VirtualKey.Enter && ViewModel.CanSave)
        {
            e.Handled = true;
            await ViewModel.SaveProfileAsync(ConfirmOverwriteAsync);
        }
    }

    private async void OnLoadClick(object sender, RoutedEventArgs e)
    {
        if (sender is FrameworkElement { Tag: ProfileListItem item })
        {
            await ViewModel.LoadProfileAsync(item);
        }
    }

    private async void OnDeleteClick(object sender, RoutedEventArgs e)
    {
        if (sender is not FrameworkElement { Tag: ProfileListItem item })
        {
            return;
        }
        if (!await ShowConfirmDialogAsync(
            title: "Delete profile?",
            content: $"Delete profile \"{item.Name}\"? This cannot be undone.",
            primaryButtonText: "Delete"))
        {
            return;
        }
        await ViewModel.DeleteProfileAsync(item);
    }

    private Task<bool> ConfirmOverwriteAsync(string name) =>
        ShowConfirmDialogAsync(
            title: $"Overwrite profile '{name}'?",
            content: $"A profile named \"{name}\" already exists. Replace it with the current lighting?",
            primaryButtonText: "Overwrite");

    private async Task<bool> ShowConfirmDialogAsync(string title, string content, string primaryButtonText)
    {
        if (_dialogOpen || XamlRoot is null)
        {
            return false;
        }
        _dialogOpen = true;
        try
        {
            var dialog = new ContentDialog
            {
                XamlRoot = XamlRoot,
                Title = title,
                Content = content,
                PrimaryButtonText = primaryButtonText,
                CloseButtonText = "Cancel",
                DefaultButton = ContentDialogButton.Close,
            };
            return await dialog.ShowAsync() == ContentDialogResult.Primary;
        }
        finally
        {
            _dialogOpen = false;
        }
    }
}
