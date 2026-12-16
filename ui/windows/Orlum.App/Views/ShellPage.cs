// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Controls;
using Orlum.App.Services;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Navigation;

namespace Orlum.App.Views;

/// <summary>
/// Base class of every page of the redesigned shell (task 3.2). It gives the page:
/// <list type="bullet">
/// <item><see cref="Request"/>: the <see cref="NavRequest"/> the shell navigated with (page key, device, section).</item>
/// <item><see cref="IsActive"/> and <see cref="OnActiveChanged"/>: true while this is the current page AND the main
/// window is visible (not hidden to the tray, not minimized). Start and stop live work here.</item>
/// <item>Section navigation: when <see cref="NavRequest.Section"/> is set, <see cref="NavigateToSection"/> runs once
/// the page is loaded; it calls <see cref="PageScaffold.BringSectionIntoView"/> on <see cref="Scaffold"/> unless
/// overridden (pages that build sections late override it, or call it again after building).</item>
/// <item><see cref="ApplyRequest"/>: called instead of a new navigation when the shell is asked to show the same
/// page again with another device or section.</item>
/// </list>
/// Services come from the <see cref="App"/> statics (<c>App.Store</c>, <c>App.Properties</c>, <c>App.Catalog</c>, …);
/// messages go to <c>App.Shell.ShowMessage</c>. Pages are not cached: each navigation creates a new instance, so
/// detach every event in <see cref="OnNavigatedFrom"/> (or <see cref="OnActiveChanged"/>). Pass
/// <see cref="NavigationToken"/> to the page's async loads: it is cancelled when the page is left.
/// </summary>
[System.Diagnostics.CodeAnalysis.SuppressMessage("Design", "CA1001", Justification = "WinUI never disposes pages; the token source is cancelled and disposed in OnNavigatedFrom.")]
public partial class ShellPage : Page
{
    private bool _navigatedTo;
    private CancellationTokenSource? _navigation;

    /// <summary>The request this page was opened with.</summary>
    public NavRequest Request { get; private set; } = new(NavKeys.Home);

    /// <summary>True while the page is current and the main window is visible.</summary>
    public bool IsActive { get; private set; }

    /// <summary>
    /// Cancelled when the user leaves the page (<see cref="OnNavigatedFrom"/>): pass it to the page's async loads so
    /// a late answer doesn't update a page that is gone. None before the page is navigated to.
    /// </summary>
    protected CancellationToken NavigationToken => _navigation?.Token ?? CancellationToken.None;

    /// <summary>The page's layout; set it from XAML (<c>x:Name="Scaffold"</c>) or code.</summary>
    protected virtual PageScaffold? Scaffold => Content as PageScaffold;

    /// <summary>Called when <see cref="IsActive"/> changes.</summary>
    protected virtual void OnActiveChanged(bool active)
    {
    }

    /// <summary>Called when the shell re-targets this page (same page key, another device or a section).</summary>
    public virtual void ApplyRequest(NavRequest request)
    {
        Request = request;
        if (request.Section is { } section)
        {
            NavigateToSection(section);
        }
    }

    /// <summary>Scroll to a section and focus it. Returns false when the page has no such section (yet).</summary>
    public virtual bool NavigateToSection(string section) => Scaffold?.BringSectionIntoView(section) ?? false;

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        Request = e.Parameter as NavRequest ?? Request;
        _navigation?.Dispose();
        _navigation = new CancellationTokenSource();
        _navigatedTo = true;
        App.WindowVisibilityChanged += OnWindowVisibilityChanged;
        UpdateActive();
        if (Request.Section is { } section)
        {
            // After layout, so the sections exist and can be scrolled to.
            DispatcherQueue.TryEnqueue(DispatcherQueuePriority.Low, () => NavigateToSection(section));
        }
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        base.OnNavigatedFrom(e);
        _navigation?.Cancel();
        _navigation?.Dispose();
        _navigation = null;
        _navigatedTo = false;
        App.WindowVisibilityChanged -= OnWindowVisibilityChanged;
        UpdateActive();
    }

    private void OnWindowVisibilityChanged(object? sender, EventArgs e) => UpdateActive();

    private void UpdateActive()
    {
        var active = _navigatedTo && App.IsWindowVisible;
        if (active != IsActive)
        {
            IsActive = active;
            OnActiveChanged(active);
        }
    }
}
