// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Lightsmith.App.ViewModels;
using Microsoft.UI.Xaml.Controls;

namespace Lightsmith.App.Views;

/// <summary>Stub page; see <see cref="StatusViewModel"/>.</summary>
public sealed partial class StatusPage : Page
{
    public StatusPage() => InitializeComponent();

    public StatusViewModel ViewModel { get; } = new();
}
