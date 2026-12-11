// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Lightsmith.App.ViewModels;
using Microsoft.UI.Xaml.Controls;

namespace Lightsmith.App.Views;

/// <summary>Stub page; see <see cref="ProfilesViewModel"/>.</summary>
public sealed partial class ProfilesPage : Page
{
    public ProfilesPage() => InitializeComponent();

    public ProfilesViewModel ViewModel { get; } = new();
}
