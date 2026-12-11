// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Lightsmith.App.ViewModels;
using Microsoft.UI.Xaml.Controls;

namespace Lightsmith.App.Views;

/// <summary>Shown by <see cref="MainWindow"/> instead of the navigation shell while not connected.</summary>
public sealed partial class DisconnectedPage : Page
{
    public DisconnectedPage() => InitializeComponent();

    public DisconnectedViewModel ViewModel { get; } = new();
}
