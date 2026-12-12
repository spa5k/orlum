// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Lightsmith.App.Services;
using Lightsmith.App.ViewModels;
using Microsoft.UI.Xaml.Controls;

namespace Lightsmith.App.Views;

/// <summary>Shown by <see cref="MainWindow"/> instead of the navigation shell while not connected.</summary>
public sealed partial class DisconnectedPage : Page
{
    public DisconnectedPage()
    {
        InitializeComponent();
        // A still page with Windows "Animation effects" off: the title already says it is connecting.
        ConnectingRing.IsActive = PreviewTimer.AnimationsEnabled;
    }

    public DisconnectedViewModel ViewModel { get; } = new();
}
