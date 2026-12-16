// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Services;
using Orlum.App.ViewModels;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.ApplicationModel.DataTransfer;

namespace Orlum.App.Views;

/// <summary>
/// Shown by <see cref="MainWindow"/> in place of the page while the service is unavailable; the sidebar stays, its
/// items paused. It goes away by itself when the connection comes back.
/// </summary>
public sealed partial class DisconnectedPage : Page
{
    public DisconnectedPage()
    {
        InitializeComponent();
        // A still ring with Windows "Animation effects" off: the title already says it is waiting.
        WaitingRing.IsActive = PreviewTimer.AnimationsEnabled;
    }

    public DisconnectedViewModel ViewModel { get; } = new();

    private void OnCopyDetails(object sender, RoutedEventArgs e)
    {
        var data = new DataPackage();
        data.SetText(ViewModel.Details);
        Clipboard.SetContent(data);
        App.Shell.Announce("Details copied");
    }
}
