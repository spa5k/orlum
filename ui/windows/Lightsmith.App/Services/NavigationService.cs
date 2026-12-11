// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Lightsmith.App.Views;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media.Animation;

namespace Lightsmith.App.Services;

/// <summary>
/// Navigation in the main window's content frame. Available as <see cref="App.Navigation"/>.
/// Pages receive the parameter in <c>OnNavigatedTo(NavigationEventArgs e)</c> as <c>e.Parameter</c>.
/// </summary>
public sealed class NavigationService
{
    private readonly Frame _frame;

    public NavigationService(Frame frame) => _frame = frame;

    public bool CanGoBack => _frame.CanGoBack;

    /// <summary>Navigate to <typeparamref name="TPage"/> (no-op when already there with the same parameter).</summary>
    public bool Navigate<TPage>(object? parameter = null) where TPage : Page => Navigate(typeof(TPage), parameter);

    public bool Navigate(Type pageType, object? parameter = null, NavigationTransitionInfo? transition = null)
    {
        if (parameter is null && _frame.CurrentSourcePageType == pageType)
        {
            return false;
        }
        return _frame.Navigate(pageType, parameter, transition ?? new EntranceNavigationTransitionInfo());
    }

    /// <summary>Open the detail page of a device; <see cref="DeviceDetailPage"/> receives <paramref name="deviceId"/> as a string.</summary>
    public bool NavigateToDevice(string deviceId) =>
        Navigate(typeof(DeviceDetailPage), deviceId, new DrillInNavigationTransitionInfo());

    public bool GoBack()
    {
        if (!_frame.CanGoBack)
        {
            return false;
        }
        _frame.GoBack();
        return true;
    }
}
