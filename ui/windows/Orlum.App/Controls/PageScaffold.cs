// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Markup;

namespace Orlum.App.Controls;

/// <summary>
/// The shared page layout: one scrolling column like Windows Settings, centred at <c>OrlumPageContentMaxWidth</c> with
/// <c>OrlumPagePadding</c>; the page title (a level-1 heading), for a subpage with the pages above it in front
/// ("Devices &gt; Aula F75", <see cref="Breadcrumbs"/>); an optional subtitle and an optional element on the right
/// (<see cref="HeaderContent"/>); then <see cref="Body"/>. Every shell page uses it:
/// <code>
/// &lt;views:ShellPage x:Class="Orlum.App.Views.ProfilesPage" ...&gt;
///     &lt;controls:PageScaffold x:Name="Scaffold" Title="Profiles"&gt;
///         &lt;StackPanel&gt; ... sections ... &lt;/StackPanel&gt;
///     &lt;/controls:PageScaffold&gt;
/// &lt;/views:ShellPage&gt;
/// </code>
/// Sections that search or a <see cref="NavRequest.Section"/> can jump to are registered with
/// <see cref="RegisterSection"/>; <see cref="BringSectionIntoView"/> scrolls to one and moves keyboard focus into it.
/// </summary>
[ContentProperty(Name = nameof(Body))]
public sealed partial class PageScaffold : UserControl
{
    public static readonly DependencyProperty TitleProperty = DependencyProperty.Register(
        nameof(Title), typeof(string), typeof(PageScaffold), new PropertyMetadata("", (d, _) => ((PageScaffold)d).ApplyText()));

    public static readonly DependencyProperty SubtitleProperty = DependencyProperty.Register(
        nameof(Subtitle), typeof(string), typeof(PageScaffold), new PropertyMetadata(null, (d, _) => ((PageScaffold)d).ApplyText()));

    public static readonly DependencyProperty HeaderContentProperty = DependencyProperty.Register(
        nameof(HeaderContent), typeof(object), typeof(PageScaffold), new PropertyMetadata(null, (d, e) => ((PageScaffold)d)._header.Content = e.NewValue));

    public static readonly DependencyProperty BodyProperty = DependencyProperty.Register(
        nameof(Body), typeof(object), typeof(PageScaffold), new PropertyMetadata(null, (d, e) => ((PageScaffold)d)._body.Content = e.NewValue));

    private readonly ScrollViewer _scroll;
    private readonly TextBlock _title;
    private readonly BreadcrumbBar _trail;
    private IReadOnlyList<Crumb> _crumbs = [];
    private readonly TextBlock _subtitle;
    private readonly ContentPresenter _header;
    private readonly ContentPresenter _body;
    private readonly List<(string Key, string Title, FrameworkElement Target)> _sections = [];

    public PageScaffold()
    {
        IsTabStop = false;
        _title = new TextBlock { Style = (Style)Application.Current.Resources[Res.TextStyle.PageTitle], TextWrapping = TextWrapping.Wrap };
        AutomationProperties.SetHeadingLevel(_title, AutomationHeadingLevel.Level1);
        _subtitle = new TextBlock
        {
            Style = (Style)Application.Current.Resources[Res.TextStyle.Body],
            TextWrapping = TextWrapping.Wrap,
            Margin = new Thickness(0, 4, 0, 0),
            Visibility = Visibility.Collapsed,
        };
        ThemeBrushes.Bind(_subtitle, TextBlock.ForegroundProperty, Res.Brush.TextSecondary);
        _header = new ContentPresenter { VerticalAlignment = VerticalAlignment.Center, HorizontalAlignment = HorizontalAlignment.Right };
        _body = new ContentPresenter { Margin = new Thickness(0, 20, 0, 0), HorizontalContentAlignment = HorizontalAlignment.Stretch };

        _trail = new BreadcrumbBar { Visibility = Visibility.Collapsed, Margin = new Thickness(0, -4, 0, -4) };
        _trail.Resources["BreadcrumbBarItemThemeFontSize"] = 28.0;
        _trail.Resources["BreadcrumbBarItemFontWeight"] = Microsoft.UI.Text.FontWeights.SemiBold;
        _trail.Resources["BreadcrumbBarChevronFontSize"] = 16.0;
        _trail.Resources["BreadcrumbBarChevronPadding"] = new Thickness(8, 4, 8, 0);
        AutomationProperties.SetHeadingLevel(_trail, AutomationHeadingLevel.Level1);
        _trail.ItemClicked += (_, e) =>
        {
            if (e.Index >= 0 && e.Index < _crumbs.Count)
            {
                App.Shell.NavigateTo(_crumbs[e.Index].Target);
            }
        };

        var titles = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
        titles.Children.Add(_title);
        titles.Children.Add(_trail);
        titles.Children.Add(_subtitle);
        var head = new Grid { ColumnSpacing = 16, MinHeight = 40 };
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        head.Children.Add(titles);
        Grid.SetColumn(_header, 1);
        head.Children.Add(_header);

        _maxWidth = (double)Application.Current.Resources[Res.Layout.PageContentMaxWidth];
        var column = new StackPanel
        {
            Padding = (Thickness)Application.Current.Resources[Res.Layout.PagePadding],
            HorizontalAlignment = HorizontalAlignment.Center,
        };
        column.Children.Add(head);
        column.Children.Add(_body);
        _scroll = new ScrollViewer
        {
            Content = column,
            HorizontalScrollMode = ScrollMode.Disabled,
            HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled,
            VerticalScrollBarVisibility = ScrollBarVisibility.Auto,
            IsTabStop = false,
            // No scroll anchoring: content that fills in after load (device tiles, sections) must not move the view.
            VerticalAnchorRatio = double.NaN,
        };
        // An explicit width: a Stretch column capped by MaxWidth was centred by its (smaller) desired width but drawn
        // at MaxWidth, so on viewports wider than 1000 px pages with narrow content slid right and were clipped.
        _scroll.SizeChanged += (_, e) => column.Width = Math.Max(0, Math.Min(e.NewSize.Width, _maxWidth));
        _column = column;
        Content = _scroll;
    }

    private readonly StackPanel _column;
    private double _maxWidth;

    /// <summary>Widest the page content grows (default <c>OrlumPageContentMaxWidth</c>); wide two-column pages raise it.</summary>
    public double ContentMaxWidth
    {
        get => _maxWidth;
        set
        {
            _maxWidth = value;
            _column.Width = Math.Max(0, Math.Min(_scroll.ActualWidth, value));
        }
    }

    /// <summary>The page title (plain words, a level-1 heading).</summary>
    public string Title { get => (string)GetValue(TitleProperty); set => SetValue(TitleProperty, value); }

    /// <summary>The pages above this one, nearest last; each opens when clicked. Empty for a sidebar page.</summary>
    public IReadOnlyList<Crumb> Breadcrumbs
    {
        get => _crumbs;
        set
        {
            _crumbs = value;
            ApplyText();
        }
    }

    /// <summary>Optional one-line text under the title (a status line, the device name).</summary>
    public string? Subtitle { get => (string?)GetValue(SubtitleProperty); set => SetValue(SubtitleProperty, value); }

    /// <summary>Optional element at the right of the title (Home's lights switch, a device picker).</summary>
    public object? HeaderContent { get => GetValue(HeaderContentProperty); set => SetValue(HeaderContentProperty, value); }

    /// <summary>The page content under the title.</summary>
    public object? Body { get => GetValue(BodyProperty); set => SetValue(BodyProperty, value); }

    /// <summary>The scroll area (for pages that need to restore or reset the scroll position).</summary>
    public ScrollViewer ScrollViewer => _scroll;

    /// <summary>Sections registered on this page, in registration order (search uses them, task 4.11).</summary>
    public IReadOnlyList<(string Key, string Title)> Sections => _sections.Select(s => (s.Key, s.Title)).ToList();

    /// <summary>
    /// Register a section that navigation can jump to: <paramref name="key"/> is what <see cref="NavRequest.Section"/>
    /// names (e.g. <c>pointer</c>, <c>buttons</c>, <c>lighting</c>), <paramref name="target"/> the element to scroll to
    /// (usually the section's header followed by its rows in one panel). Re-registering a key replaces it.
    /// </summary>
    public void RegisterSection(string key, string title, FrameworkElement target)
    {
        _sections.RemoveAll(s => s.Key == key);
        _sections.Add((key, title, target));
    }

    /// <summary>Forget every registered section (call before rebuilding a page's sections).</summary>
    public void ClearSections() => _sections.Clear();

    /// <summary>Scroll the section into view and move keyboard focus to its first focusable element.</summary>
    public bool BringSectionIntoView(string key)
    {
        var target = _sections.FirstOrDefault(s => string.Equals(s.Key, key, StringComparison.OrdinalIgnoreCase)).Target;
        if (target is null)
        {
            return false;
        }
        target.StartBringIntoView(new BringIntoViewOptions
        {
            VerticalAlignmentRatio = 0,
            AnimationDesired = PreviewTimer.AnimationsEnabled,
        });
        if (FocusManager.FindFirstFocusableElement(target) is Control c)
        {
            c.Focus(FocusState.Keyboard);
        }
        else if (target is Control self)
        {
            self.Focus(FocusState.Keyboard);
        }
        return true;
    }

    private void ApplyText()
    {
        var trail = _crumbs.Count > 0;
        _title.Text = Title;
        _title.Visibility = trail ? Visibility.Collapsed : Visibility.Visible;
        _trail.Visibility = trail ? Visibility.Visible : Visibility.Collapsed;
        if (trail)
        {
            string[] items = [.. _crumbs.Select(c => c.Title), Title];
            if (_trail.ItemsSource is not string[] shown || !shown.SequenceEqual(items))
            {
                _trail.ItemsSource = items;
            }
            AutomationProperties.SetName(_trail, Title);
        }
        _subtitle.Text = Subtitle ?? "";
        _subtitle.Visibility = string.IsNullOrEmpty(Subtitle) ? Visibility.Collapsed : Visibility.Visible;
    }
}

/// <summary>A page above the current one in <see cref="PageScaffold.Breadcrumbs"/>.</summary>
public sealed record Crumb(string Title, NavRequest Target)
{
    /// <summary>"Devices", above every device page and Add a device.</summary>
    public static Crumb Devices { get; } = new("Devices", new NavRequest(NavKeys.Devices));
}
