// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using CommunityToolkit.Mvvm.ComponentModel;
using Lightsmith.App.Services;

namespace Lightsmith.App.ViewModels;

/// <summary>Base for page view models: shortcuts to the app-wide singletons (design D4, no DI container).</summary>
public abstract partial class ViewModelBase : ObservableObject
{
    public ConnectionService Connection => App.Connection;

    public LightingStore Store => App.Store;

    public NavigationService Navigation => App.Navigation;
}
