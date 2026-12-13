// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using CommunityToolkit.Mvvm.ComponentModel;
using Orlum.App.Services;

namespace Orlum.App.ViewModels;

/// <summary>Base for page view models: shortcuts to the app-wide singletons (design D4, no DI container).</summary>
public abstract partial class ViewModelBase : ObservableObject
{
    public ConnectionService Connection => App.Connection;

    public LightingStore Store => App.Store;

    public NavigationService Navigation => App.Navigation;
}
