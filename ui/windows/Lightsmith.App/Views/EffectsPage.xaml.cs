// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Lightsmith.App.ViewModels;
using Microsoft.UI.Xaml.Controls;

namespace Lightsmith.App.Views;

/// <summary>Stub page; see <see cref="EffectsViewModel"/>.</summary>
public sealed partial class EffectsPage : Page
{
    public EffectsPage() => InitializeComponent();

    public EffectsViewModel ViewModel { get; } = new();
}
