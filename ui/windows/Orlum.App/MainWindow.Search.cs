// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Controls;
using Orlum.App.Services;
using Orlum.App.Views;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;

namespace Orlum.App;

/// <summary>
/// Search at the top of the sidebar. The index (<see cref="SearchIndex"/>) is rebuilt from what exists every time
/// the box gets focus or the text changes, so it always matches the sidebar, the connected devices and the profiles.
/// Typing filters; arrow keys move through the results; Enter opens the highlighted result, or the first one. Choosing
/// a result opens its page, scrolls to the section and moves focus there. Ctrl+E or Ctrl+F focuses the box.
/// </summary>
public sealed partial class MainWindow
{
    private static readonly TimeSpan SectionFallbackDelay = TimeSpan.FromMilliseconds(250);

    private IReadOnlyList<SearchItem> _searchIndex = [];

    private void OnSearchAccelerator(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        if (!App.Connection.IsConnected)
        {
            return;
        }
        args.Handled = true;
        FocusSearch();
    }

    /// <summary>Move keyboard focus to the search box, opening the sidebar first when it is folded away.</summary>
    public void FocusSearch()
    {
        if (!NavView.IsPaneOpen)
        {
            NavView.IsPaneOpen = true;
            DispatcherQueue.TryEnqueue(Microsoft.UI.Dispatching.DispatcherQueuePriority.Low, () => SearchBox.Focus(FocusState.Keyboard));
            return;
        }
        SearchBox.Focus(FocusState.Keyboard);
    }

    private void OnSearchGotFocus(object sender, RoutedEventArgs e) => RebuildSearchIndex();

    private void RebuildSearchIndex()
    {
        var page = ContentFrame.Content as ShellPage;
        var sections = (page?.Content as PageScaffold)?.Sections ?? [];
        _searchIndex = SearchIndex.BuildFromApp(CurrentEntries, page?.Request.Key, sections);
    }

    private void OnSearchTextChanged(AutoSuggestBox sender, AutoSuggestBoxTextChangedEventArgs args)
    {
        if (args.Reason != AutoSuggestionBoxTextChangeReason.UserInput)
        {
            return;
        }
        if (string.IsNullOrWhiteSpace(sender.Text))
        {
            sender.ItemsSource = null;
            return;
        }
        RebuildSearchIndex();
        var results = SearchIndex.Query(_searchIndex, sender.Text);
        sender.ItemsSource = results.Count > 0 ? results.Cast<object>().ToList() : new List<object> { SearchItem.NothingFound };
    }

    private void OnSearchQuerySubmitted(AutoSuggestBox sender, AutoSuggestBoxQuerySubmittedEventArgs args)
    {
        var item = args.ChosenSuggestion as SearchItem;
        if (item?.Kind == SearchKind.Nothing)
        {
            return;
        }
        if (item is null && args.ChosenSuggestion is null && !string.IsNullOrWhiteSpace(args.QueryText))
        {
            RebuildSearchIndex();
            item = SearchIndex.Query(_searchIndex, args.QueryText) is [var first, ..] ? first : null;
        }
        if (item is null)
        {
            Announce("Nothing found");
            return;
        }
        sender.Text = "";
        sender.ItemsSource = null;
        OpenSearchResult(item);
    }

    /// <summary>Open a result: its page, then its section (scrolled to and focused).</summary>
    public void OpenSearchResult(SearchItem item)
    {
        if (NavView.DisplayMode != NavigationViewDisplayMode.Expanded && NavView.IsPaneOpen)
        {
            NavView.IsPaneOpen = false;
        }
        if (!NavigateTo(item.Target))
        {
            return;
        }
        Announce($"Opened {item}");
        var section = item.Target.Section;
        if (section is null || section.StartsWith("profile:", StringComparison.Ordinal))
        {
            if (section is null)
            {
                FocusPageStart();
            }
            return;
        }
        // The page scrolls to the section itself (ShellPage). A page that names its sections differently from the
        // search table gets a second chance by title or synonym once it has built its sections.
        var timer = DispatcherQueue.CreateTimer();
        timer.Interval = SectionFallbackDelay;
        timer.IsRepeating = false;
        timer.Tick += (_, _) =>
        {
            if (ContentFrame.Content is not ShellPage page || page.Request.Key != item.Target.Key || page.Content is not PageScaffold scaffold)
            {
                return;
            }
            var sections = scaffold.Sections;
            if (sections.Any(s => string.Equals(s.Key, section, StringComparison.OrdinalIgnoreCase)))
            {
                return;
            }
            var words = new[] { item.Title }.Concat(item.Synonyms).Select(w => w.ToLowerInvariant()).ToList();
            var match = sections.FirstOrDefault(s => string.Equals(s.Title, item.Title, StringComparison.OrdinalIgnoreCase)).Key
                ?? sections.FirstOrDefault(s => words.Any(w => s.Title.Contains(w, StringComparison.OrdinalIgnoreCase)
                    || w.Contains(s.Title.ToLowerInvariant(), StringComparison.Ordinal))).Key;
            if (match is null || !scaffold.BringSectionIntoView(match))
            {
                FocusPageStart();
            }
        };
        timer.Start();
    }

    private void FocusPageStart() =>
        DispatcherQueue.TryEnqueue(Microsoft.UI.Dispatching.DispatcherQueuePriority.Low, () =>
        {
            if (FocusManager.FindFirstFocusableElement(ContentFrame) is Control first)
            {
                first.Focus(FocusState.Keyboard);
            }
        });
}
