// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Services;
using Orlum.App.ViewModels;
using Microsoft.UI.Xaml.Controls;

namespace Orlum.App.Views;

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
