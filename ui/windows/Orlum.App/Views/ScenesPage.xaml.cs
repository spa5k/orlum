// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Collections.Specialized;
using System.ComponentModel;
using Orlum.App.Controls;
using Orlum.App.Services;
using Orlum.Client;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Input;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Navigation;
using Microsoft.UI.Xaml.Shapes;
using Windows.System;
using DispatcherQueuePriority = Microsoft.UI.Dispatching.DispatcherQueuePriority;
using Windows.UI;
using Windows.UI.Core;

namespace Orlum.App.Views;

/// <summary>
/// Scenes (task 4.8, spec "Scenes page"; layout from design sample "Scenes B"): the scenes in display order
/// (<see cref="SceneService.Ordered"/>) with their colours as dots and the current one marked, beside the selected
/// scene's details: its colours as solid blocks, Switch, Update with current look, Rename, and (for the scene that is
/// on) what each device shows. Selecting a scene shows it; Enter, a double-click or Switch turns it on. Each scene's "More options" menu (also the context menu, Shift+F10) offers: switch, update with current
/// lighting (asks first, then <c>profiles.save</c> with <c>overwrite: true</c>), rename and change icon
/// (<c>profiles.set_meta</c>), move up/down, and delete (asks first). Scenes reorder by drag or Alt+Up/Alt+Down; the new
/// order is written as <c>order</c> with <c>profiles.set_meta</c> and announced. Without the daemon's
/// <c>scene_meta</c> capability, rename, icon and reorder are not offered (a note says why) and <c>set_meta</c> is never
/// called. With no scenes the page offers the starter scenes and saving the current lighting.
/// Sections: <c>scenes</c>, <c>details</c>; <c>scene:&lt;name&gt;</c> selects and focuses that scene (search).
/// </summary>
public sealed partial class ScenesPage : ShellPage
{
    private const int OrderStep = 10;
    private const double ListWidth = 340;
    private const double SideBySideWidth = 820;

    private readonly ListView _list = new()
    {
        SelectionMode = ListViewSelectionMode.Single,
        SingleSelectionFollowsFocus = true,
        IsItemClickEnabled = false,
        Padding = new Thickness(0),
    };
    private readonly Grid _layout = new() { ColumnSpacing = 20, RowSpacing = 16 };
    private readonly StackPanel _listSection = new() { Spacing = 8 };
    private readonly Card _empty = new();
    private readonly Card _metaNote = new();
    private readonly Button _starterButton = new() { Style = (Style)Application.Current.Resources["AccentButtonStyle"] };
    private readonly ProgressRing _starterBusy = new() { Width = 16, Height = 16, IsActive = false, Visibility = Visibility.Collapsed };
    private readonly TextBlock _orderHint = new() { TextWrapping = TextWrapping.Wrap };

    // The selected scene's details.
    private readonly Border _detail = new() { BorderThickness = new Thickness(1), Padding = new Thickness(24, 20, 24, 22) };
    private readonly TextBlock _dName = new() { FontSize = 24, FontWeight = Microsoft.UI.Text.FontWeights.SemiBold, TextTrimming = TextTrimming.CharacterEllipsis };
    private readonly StatusPill _dOn = new() { Text = "On now", Kind = StatusKind.Good, VerticalAlignment = VerticalAlignment.Center };
    private readonly Button _dMore = new()
    {
        Content = new FontIcon { Glyph = "", FontSize = 14 },
        Padding = new Thickness(8),
        Background = new SolidColorBrush(Microsoft.UI.Colors.Transparent),
        BorderThickness = new Thickness(0),
        VerticalAlignment = VerticalAlignment.Center,
    };
    private readonly TextBlock _dCaption = new() { TextWrapping = TextWrapping.Wrap };
    private readonly Grid _dSwatches = new() { ColumnSpacing = 4, Height = 44, Margin = new Thickness(0, 18, 0, 18) };
    private readonly Button _dSwitch = new() { Style = (Style)Application.Current.Resources["AccentButtonStyle"] };
    private readonly Button _dUpdate = new() { Content = "Update with current look" };
    private readonly Button _dRename = new() { Content = "Rename" };
    private readonly TextBlock _dDevicesTitle = new() { Text = "What each device shows", Margin = new Thickness(0, 24, 0, 8) };
    private readonly TextBlock _dDevicesNote = new() { TextWrapping = TextWrapping.Wrap };
    private readonly StackPanel _dDevices = new();

    private readonly HashSet<DeviceItem> _watched = [];
    private bool _rebuildQueued;
    private bool _detailQueued;
    private bool _rebuilding;
    private bool _busy;
    private bool _updatingSwitch;
    private bool _switchBusy;
    private string? _focusAfterRebuild;
    private bool _focusFirstAfterRebuild;
    private string? _selectAfterRebuild;

    public ScenesPage()
    {
        InitializeComponent();
        AutomationProperties.SetName(_list, "Scenes");
        _list.ItemContainerStyle = (Style)Application.Current.Resources["LsSceneRowItemStyle"];
        _list.SelectionChanged += OnSelectionChanged;
        _list.DragItemsCompleted += OnDragCompleted;
        _list.PreviewKeyDown += OnListPreviewKeyDown;
        ActualThemeChanged += (_, _) => MarkSelection();
        BuildStatic();
    }

    private static bool HasMeta => App.Capabilities.HasSceneMeta;

    // ------------------------------------------------------------------ lifetime

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        App.Store.Profiles.CollectionChanged += OnProfilesChanged;
        App.Store.PropertyChanged += OnStoreChanged;
        App.Store.Devices.CollectionChanged += OnDevicesChanged;
        App.Capabilities.Changed += OnCapabilitiesChanged;
        WatchDevices();
        Rebuild();
        UpdateSwitch();
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        base.OnNavigatedFrom(e);
        App.Store.Profiles.CollectionChanged -= OnProfilesChanged;
        App.Store.PropertyChanged -= OnStoreChanged;
        App.Store.Devices.CollectionChanged -= OnDevicesChanged;
        App.Capabilities.Changed -= OnCapabilitiesChanged;
        foreach (var d in _watched)
        {
            d.PropertyChanged -= OnDeviceChanged;
        }
        _watched.Clear();
    }

    private void OnProfilesChanged(object? sender, NotifyCollectionChangedEventArgs e) => QueueRebuild();

    private void OnCapabilitiesChanged(object? sender, EventArgs e) => QueueRebuild();

    private void OnStoreChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName == nameof(LightingStore.ActiveProfile))
        {
            QueueRebuild();
        }
    }

    private void OnDevicesChanged(object? sender, NotifyCollectionChangedEventArgs e)
    {
        WatchDevices();
        QueueDetail();
    }

    private void OnDeviceChanged(object? sender, PropertyChangedEventArgs e) => QueueDetail();

    private void WatchDevices()
    {
        var now = App.Store.Devices.ToHashSet();
        foreach (var d in _watched.Where(d => !now.Contains(d)).ToList())
        {
            d.PropertyChanged -= OnDeviceChanged;
            _watched.Remove(d);
        }
        foreach (var d in now.Where(_watched.Add))
        {
            d.PropertyChanged += OnDeviceChanged;
        }
    }

    /// <summary>profiles.list arrives as Clear + Add…: rebuild once after the burst.</summary>
    private void QueueRebuild()
    {
        if (_rebuildQueued)
        {
            return;
        }
        _rebuildQueued = true;
        DispatcherQueue.TryEnqueue(DispatcherQueuePriority.Low, () =>
        {
            _rebuildQueued = false;
            Rebuild();
            UpdateSwitch();
        });
    }

    /// <summary>Device state arrives one device at a time: refresh the details once after the burst.</summary>
    private void QueueDetail()
    {
        if (_detailQueued)
        {
            return;
        }
        _detailQueued = true;
        DispatcherQueue.TryEnqueue(DispatcherQueuePriority.Low, () =>
        {
            _detailQueued = false;
            UpdateDetail();
            UpdateSwitch();
        });
    }

    public override bool NavigateToSection(string section)
    {
        if (section.StartsWith("scene:", StringComparison.Ordinal))
        {
            var name = section["scene:".Length..];
            if (ItemFor(name) is { } item)
            {
                _list.SelectedItem = item;
                _list.ScrollIntoView(item);
                DispatcherQueue.TryEnqueue(DispatcherQueuePriority.Low, () => FocusScene(name));
                return true;
            }
            _selectAfterRebuild = name;
            return PageLayout.BringSectionIntoView("scenes");
        }
        return base.NavigateToSection(section);
    }

    // ------------------------------------------------------------------ building

    private void BuildStatic()
    {
        // Older service: say why some actions are missing (design D12).
        var noteText = new TextBlock
        {
            Text = "This version of the Orlum service can switch, save and delete scenes, but can't rename them, "
                + "change their icons or put them in order. Updating Orlum adds these.",
            TextWrapping = TextWrapping.Wrap,
            Style = (Style)Application.Current.Resources["LsBodyTextStyle"],
        };
        var noteRow = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 12 };
        noteRow.Children.Add(new FontIcon { Glyph = Glyphs.Info, FontSize = 16, VerticalAlignment = VerticalAlignment.Top });
        noteRow.Children.Add(noteText);
        noteText.MaxWidth = 820;
        _metaNote.Content = noteRow;
        _metaNote.Margin = new Thickness(0, 0, 0, 16);
        AutomationProperties.SetName(_metaNote, "Some scene actions are not available");

        // Empty state: starter scenes and saving the current lighting.
        var emptyPanel = new StackPanel { Spacing = 12 };
        var emptyTitle = new TextBlock { Text = "No scenes yet", Style = (Style)Application.Current.Resources["LsSectionTitleTextStyle"] };
        AutomationProperties.SetHeadingLevel(emptyTitle, AutomationHeadingLevel.Level2);
        emptyPanel.Children.Add(emptyTitle);
        emptyPanel.Children.Add(new TextBlock
        {
            Text = "A scene remembers how all your lights look, so you can go back to it with one click. "
                + "Start with four ready-made scenes (Lights off, Work, Evening and Gaming), or save how your lights look now. "
                + "Creating the starter scenes doesn't change your lights.",
            TextWrapping = TextWrapping.Wrap,
            Style = (Style)Application.Current.Resources["LsBodyTextStyle"],
        });
        var starterContent = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        starterContent.Children.Add(_starterBusy);
        starterContent.Children.Add(new TextBlock { Text = "Create starter scenes" });
        _starterButton.Content = starterContent;
        AutomationProperties.SetName(_starterButton, "Create starter scenes");
        _starterButton.Click += (_, _) => CreateStartersAsync().SafeFireAndForget("CreateStarters");
        var save = new Button { Content = "Save current lighting as a scene" };
        save.Click += (_, _) => OnNewSceneClicked(save, new RoutedEventArgs());
        var buttons = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        buttons.Children.Add(_starterButton);
        buttons.Children.Add(save);
        emptyPanel.Children.Add(buttons);
        _empty.Content = emptyPanel;
        AutomationProperties.SetName(_empty, "No scenes yet");

        // Left: the scenes, then "save current look" and the reorder hint.
        var listTitle = new TextBlock { Text = "Your scenes", Style = (Style)Application.Current.Resources["LsBodyStrongTextStyle"] };
        AutomationProperties.SetHeadingLevel(listTitle, AutomationHeadingLevel.Level2);
        var saveIcon = new FontIcon { Glyph = "", FontSize = 14 };
        var saveText = new TextBlock { Text = "Save current look as a scene" };
        var saveRow = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 12 };
        saveRow.Children.Add(saveIcon);
        saveRow.Children.Add(saveText);
        var saveCurrent = new Button
        {
            Content = saveRow,
            HorizontalAlignment = HorizontalAlignment.Stretch,
            HorizontalContentAlignment = HorizontalAlignment.Left,
            Padding = new Thickness(16, 12, 16, 12),
        };
        AutomationProperties.SetName(saveCurrent, "Save current look as a scene");
        saveCurrent.Click += (_, _) => OnNewSceneClicked(saveCurrent, new RoutedEventArgs());
        _orderHint.Style = (Style)Application.Current.Resources["LsCaptionTextStyle"];
        ThemeBrushes.Bind(_orderHint, TextBlock.ForegroundProperty, "LsTextSecondaryBrush");
        _listSection.Children.Add(listTitle);
        _listSection.Children.Add(_list);
        _listSection.Children.Add(saveCurrent);
        _listSection.Children.Add(_orderHint);

        // Right: the selected scene.
        _detail.CornerRadius = (CornerRadius)Application.Current.Resources["LsCardCornerRadius"];
        ThemeBrushes.Bind(_detail, Border.BackgroundProperty, "LsCardBrush");
        ThemeBrushes.Bind(_detail, Border.BorderBrushProperty, "LsCardStrokeBrush");
        AutomationProperties.SetHeadingLevel(_dName, AutomationHeadingLevel.Level2);
        ToolTipService.SetToolTip(_dMore, "More options");
        var head = new Grid { ColumnSpacing = 12 };
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        head.Children.Add(_dName);
        Grid.SetColumn(_dOn, 1);
        _dOn.HorizontalAlignment = HorizontalAlignment.Left;
        head.Children.Add(_dOn);
        Grid.SetColumn(_dMore, 2);
        head.Children.Add(_dMore);
        _dCaption.Style = (Style)Application.Current.Resources["LsCaptionTextStyle"];
        ThemeBrushes.Bind(_dCaption, TextBlock.ForegroundProperty, "LsTextSecondaryBrush");
        AutomationProperties.SetAccessibilityView(_dSwatches, AccessibilityView.Raw);

        _dSwitch.Click += (_, _) => { if (SelectedScene() is { } s) { SwitchAsync(s).SafeFireAndForget("Switch"); } };
        _dUpdate.Click += (_, _) => { if (SelectedScene() is { } s) { UpdateAsync(s).SafeFireAndForget("Update"); } };
        _dRename.Click += (_, _) => { if (SelectedScene() is { } s) { RenameAsync(s).SafeFireAndForget("Rename"); } };
        var actions = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        actions.Children.Add(_dSwitch);
        actions.Children.Add(_dUpdate);
        actions.Children.Add(_dRename);

        _dDevicesTitle.Style = (Style)Application.Current.Resources["LsBodyStrongTextStyle"];
        _dDevicesNote.Style = (Style)Application.Current.Resources["LsCaptionTextStyle"];
        ThemeBrushes.Bind(_dDevicesNote, TextBlock.ForegroundProperty, "LsTextSecondaryBrush");

        var detail = new StackPanel();
        detail.Children.Add(head);
        detail.Children.Add(_dCaption);
        detail.Children.Add(_dSwatches);
        detail.Children.Add(actions);
        detail.Children.Add(_dDevicesTitle);
        detail.Children.Add(_dDevicesNote);
        detail.Children.Add(_dDevices);
        _detail.Child = detail;
        AutomationProperties.SetName(_detail, "Scene details");

        _layout.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(ListWidth) });
        _layout.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        _layout.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        _layout.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        _layout.Children.Add(_listSection);
        _layout.Children.Add(_detail);
        _layout.SizeChanged += (_, e) => Arrange(e.NewSize.Width);
        Arrange(1000);

        Sections.Children.Add(_metaNote);
        Sections.Children.Add(_empty);
        Sections.Children.Add(_layout);
        PageLayout.RegisterSection("scenes", "Your scenes", _listSection);
        PageLayout.RegisterSection("details", "Scene details", _detail);
    }

    /// <summary>Side by side on wide windows; the details go under the list below <see cref="SideBySideWidth"/>.</summary>
    private void Arrange(double width)
    {
        var wide = width >= SideBySideWidth;
        _layout.ColumnDefinitions[0].Width = wide ? new GridLength(ListWidth) : new GridLength(1, GridUnitType.Star);
        _layout.ColumnDefinitions[1].Width = wide ? new GridLength(1, GridUnitType.Star) : new GridLength(0);
        _layout.ColumnSpacing = wide ? 20 : 0;
        Grid.SetColumn(_detail, wide ? 1 : 0);
        Grid.SetRow(_detail, wide ? 0 : 1);
        _detail.VerticalAlignment = VerticalAlignment.Top;
        _listSection.VerticalAlignment = VerticalAlignment.Top;
    }

    private void Rebuild()
    {
        var scenes = SceneService.Ordered(App.Store.Profiles);
        var connected = App.Connection.IsConnected;
        NewSceneButton.IsEnabled = connected && !_busy;
        _metaNote.Visibility = HasMeta || scenes.Count == 0 ? Visibility.Collapsed : Visibility.Visible;
        _empty.Visibility = scenes.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
        _layout.Visibility = scenes.Count == 0 ? Visibility.Collapsed : Visibility.Visible;
        _starterButton.IsEnabled = connected && !_busy;

        _list.CanReorderItems = HasMeta && scenes.Count > 1;
        _list.CanDragItems = _list.CanReorderItems;
        _list.AllowDrop = _list.CanReorderItems;
        _orderHint.Text = HasMeta && scenes.Count > 1
            ? "Drag a scene, or press Alt+Up or Alt+Down, to change the order. Enter or a double-click switches to it."
            : "Enter or a double-click switches to a scene.";

        // Keep keyboard focus on the same scene across the rebuild.
        var focusedName = _focusAfterRebuild ?? FocusedSceneName();
        if (_focusFirstAfterRebuild && scenes.Count > 0)
        {
            focusedName = scenes[0].Name;
            _focusFirstAfterRebuild = false;
        }
        _focusAfterRebuild = null;
        // Keep the selection; else the scene that is on; else the first.
        var selectedName = _selectAfterRebuild ?? SelectedScene()?.Name;
        _selectAfterRebuild = null;
        if (selectedName is null || scenes.All(s => s.Name != selectedName))
        {
            selectedName = scenes.FirstOrDefault(s => s.Name == App.Store.ActiveProfile)?.Name ?? (scenes.Count > 0 ? scenes[0].Name : null);
        }

        _rebuilding = true;
        _list.Items.Clear();
        for (var i = 0; i < scenes.Count; i++)
        {
            _list.Items.Add(CreateItem(scenes[i], i, scenes.Count));
        }
        if (selectedName is not null && ItemFor(selectedName) is { } selected)
        {
            _list.SelectedItem = selected;
        }
        _rebuilding = false;
        MarkSelection();
        UpdateDetail();
        if (focusedName is not null)
        {
            DispatcherQueue.TryEnqueue(DispatcherQueuePriority.Low, () => FocusScene(focusedName));
        }
    }

    private ListViewItem CreateItem(ProfileSummary scene, int index, int count)
    {
        var name = SceneService.DisplayName(scene);
        var isCurrent = scene.Name == App.Store.ActiveProfile;

        var dots = Dots(scene, 11, 4);
        dots.Width = 58;
        var title = new TextBlock
        {
            Text = name,
            Style = (Style)Application.Current.Resources["LsBodyStrongTextStyle"],
            TextTrimming = TextTrimming.CharacterEllipsis,
        };
        var description = Describe(scene);
        var desc = new TextBlock
        {
            Text = LookWords(scene),
            Style = (Style)Application.Current.Resources["LsCaptionTextStyle"],
            TextTrimming = TextTrimming.CharacterEllipsis,
        };
        ThemeBrushes.Bind(desc, TextBlock.ForegroundProperty, "LsTextSecondaryBrush");
        var texts = new StackPanel { Spacing = 1, VerticalAlignment = VerticalAlignment.Center };
        texts.Children.Add(title);
        texts.Children.Add(desc);

        var grid = new Grid { ColumnSpacing = 12, Padding = new Thickness(16, 11, 14, 11) };
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.Children.Add(dots);
        Grid.SetColumn(texts, 1);
        grid.Children.Add(texts);
        if (isCurrent)
        {
            var on = new StatusPill { Text = "On", Kind = StatusKind.Good, VerticalAlignment = VerticalAlignment.Center };
            AutomationProperties.SetAccessibilityView(on, AccessibilityView.Raw);
            Grid.SetColumn(on, 2);
            grid.Children.Add(on);
        }
        foreach (var t in new UIElement[] { dots, title, desc })
        {
            AutomationProperties.SetAccessibilityView(t, AccessibilityView.Raw);
        }

        var item = new ListViewItem { Content = grid, Tag = scene };
        item.ContextFlyout = BuildMenu(scene, index, count);
        item.DoubleTapped += (_, _) => SwitchAsync(scene).SafeFireAndForget("Switch");
        AutomationProperties.SetName(item, isCurrent ? $"{name}, current scene" : name);
        AutomationProperties.SetHelpText(item, HasMeta
            ? $"{description}. Press Enter to switch. Alt+Up or Alt+Down changes the order. Shift+F10 for more options."
            : $"{description}. Press Enter to switch. Shift+F10 for more options.");
        AutomationProperties.SetPositionInSet(item, index + 1);
        AutomationProperties.SetSizeOfSet(item, count);
        return item;
    }

    /// <summary>The scene's colours as small solid dots.</summary>
    private static StackPanel Dots(ProfileSummary scene, double size, int max)
    {
        var dots = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 4, VerticalAlignment = VerticalAlignment.Center };
        var colours = scene.Preview is { LightsOn: false } ? [] : LookColors.Distinct(SceneService.PreviewColors(scene, 60)).Take(max).ToList();
        if (colours.Count == 0)
        {
            var off = new Ellipse { Width = size, Height = size, StrokeThickness = 1 };
            ThemeBrushes.Bind(off, Shape.StrokeProperty, "LsTextSecondaryBrush");
            dots.Children.Add(off);
        }
        foreach (var c in colours)
        {
            dots.Children.Add(new Ellipse { Width = size, Height = size, Fill = new SolidColorBrush(c) });
        }
        return dots;
    }

    /// <summary>"Warm white", "Lights off", "Several colours".</summary>
    private static string LookWords(ProfileSummary scene)
    {
        if (scene.Preview is { LightsOn: false })
        {
            return "Lights off";
        }
        var colors = scene.Preview?.Colors ?? [];
        if (colors.Count == 0)
        {
            return "Scene";
        }
        var distinct = colors.Select(c => ColorNames.Describe(c)).Distinct().ToList();
        return distinct.Count == 1 ? distinct[0] : "Several colours";
    }

    /// <summary>"Warm white · 3 devices", "Lights off", "Several colours · 5 devices".</summary>
    private static string Describe(ProfileSummary scene)
    {
        var n = scene.DeviceCount;
        var devices = n is null ? null : n == 1 ? "1 device" : $"{n} devices";
        var look = LookWords(scene);
        return devices is null ? look : $"{look} · {devices}";
    }

    // ------------------------------------------------------------------ details

    private ProfileSummary? SelectedScene() => (_list.SelectedItem as ListViewItem)?.Tag as ProfileSummary;

    private void OnSelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (!_rebuilding)
        {
            MarkSelection();
            UpdateDetail();
        }
    }

    /// <summary>The selected scene's card gets an accent border (the card style hides the list's own selection look).</summary>
    private void MarkSelection()
    {
        var accent = ThemeBrushes.Resolve(this, "LsAccentBrush");
        var stroke = ThemeBrushes.Resolve(this, "LsCardStrokeBrush");
        foreach (var item in _list.Items.OfType<ListViewItem>())
        {
            var selected = ReferenceEquals(item, _list.SelectedItem);
            item.BorderBrush = selected ? accent : stroke;
            item.BorderThickness = new Thickness(selected ? 2 : 1);
        }
    }

    private void UpdateDetail()
    {
        if (SelectedScene() is not { } scene)
        {
            _detail.Visibility = Visibility.Collapsed;
            return;
        }
        _detail.Visibility = Visibility.Visible;
        var name = SceneService.DisplayName(scene);
        var isCurrent = scene.Name == App.Store.ActiveProfile;
        var scenes = SceneService.Ordered(App.Store.Profiles);
        var index = scenes.ToList().FindIndex(s => s.Name == scene.Name);

        _dName.Text = name;
        _dOn.Visibility = isCurrent ? Visibility.Visible : Visibility.Collapsed;
        _dCaption.Text = DateTimeOffset.TryParse(scene.Modified, out var saved)
            ? $"{Describe(scene)} · saved {saved.LocalDateTime:d MMM}"
            : Describe(scene);
        _dMore.Flyout = BuildMenu(scene, Math.Max(0, index), scenes.Count);
        AutomationProperties.SetName(_dMore, $"More options for {name}");

        // Solid colour blocks; a dark block with words when the scene turns the lights off.
        _dSwatches.Children.Clear();
        _dSwatches.ColumnDefinitions.Clear();
        var colours = scene.Preview is { LightsOn: false } ? [] : LookColors.Distinct(SceneService.PreviewColors(scene, 60)).Take(6).ToList();
        if (colours.Count == 0)
        {
            var off = new Border { CornerRadius = new CornerRadius(6), BorderThickness = new Thickness(1) };
            ThemeBrushes.Bind(off, Border.BackgroundProperty, "LsHoverBrush");
            ThemeBrushes.Bind(off, Border.BorderBrushProperty, "LsCardStrokeBrush");
            var words = new TextBlock
            {
                Text = scene.Preview is { LightsOn: false } ? "Lights off" : "No preview",
                HorizontalAlignment = HorizontalAlignment.Center,
                VerticalAlignment = VerticalAlignment.Center,
                Style = (Style)Application.Current.Resources["LsCaptionTextStyle"],
            };
            ThemeBrushes.Bind(words, TextBlock.ForegroundProperty, "LsTextSecondaryBrush");
            off.Child = words;
            _dSwatches.Children.Add(off);
        }
        for (var i = 0; i < colours.Count; i++)
        {
            _dSwatches.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            var first = i == 0;
            var last = i == colours.Count - 1;
            var block = new Border
            {
                Background = new SolidColorBrush(colours[i]),
                CornerRadius = new CornerRadius(first ? 6 : 0, last ? 6 : 0, last ? 6 : 0, first ? 6 : 0),
            };
            Grid.SetColumn(block, i);
            _dSwatches.Children.Add(block);
        }

        var connected = App.Connection.IsConnected;
        _dSwitch.Content = isCurrent ? $"{name} is on" : $"Switch to {name}";
        _dSwitch.IsEnabled = connected && !isCurrent;
        AutomationProperties.SetName(_dSwitch, isCurrent ? $"{name} is on" : $"Switch to {name}");
        _dUpdate.IsEnabled = connected;
        AutomationProperties.SetHelpText(_dUpdate, $"{name} remembers how all your lights look right now");
        _dRename.Visibility = HasMeta ? Visibility.Visible : Visibility.Collapsed;
        _dRename.IsEnabled = connected;

        // What each device shows: only known for the scene that is on (a saved scene sends just its colours).
        _dDevices.Children.Clear();
        if (!isCurrent)
        {
            _dDevicesNote.Text = $"Switch to {name} to see what each device shows.";
            _dDevicesNote.Visibility = Visibility.Visible;
            return;
        }
        var devices = MasterLights.LightingDevices.ToList();
        _dDevicesNote.Visibility = devices.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
        _dDevicesNote.Text = "No device with lights is connected.";
        foreach (var d in devices)
        {
            _dDevices.Children.Add(DeviceRow(d));
        }
    }

    private static Grid DeviceRow(DeviceItem d)
    {
        var lit = d.Source is not null and not OffSource;
        var look = d.Status != DeviceStatus.Ok ? DeviceNotice.StatusWords(d.Status, d.Kind, d.Id)
            : lit ? DevicePreview.Describe(d.Source, App.Store.Effects) : "Off";

        var iconBox = new Border { Width = 30, Height = 30, CornerRadius = new CornerRadius(6) };
        ThemeBrushes.Bind(iconBox, Border.BackgroundProperty, "LsWellBrush");
        iconBox.Child = new FontIcon { Glyph = NavigationModel.KindGlyph(d.Kind), FontSize = 15 };
        var name = new TextBlock
        {
            Text = d.Name,
            Style = (Style)Application.Current.Resources["LsBodyStrongTextStyle"],
            VerticalAlignment = VerticalAlignment.Center,
            TextTrimming = TextTrimming.CharacterEllipsis,
        };
        var words = new TextBlock
        {
            Text = look,
            Style = (Style)Application.Current.Resources["LsCaptionTextStyle"],
            VerticalAlignment = VerticalAlignment.Center,
        };
        ThemeBrushes.Bind(words, TextBlock.ForegroundProperty, "LsTextSecondaryBrush");
        var dots = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 4, VerticalAlignment = VerticalAlignment.Center, MinWidth = 10 };
        foreach (var c in LookColors.Distinct(LookColors.Sample(d.Source)).Take(3))
        {
            dots.Children.Add(new Ellipse { Width = 10, Height = 10, Fill = new SolidColorBrush(c) });
        }
        if (dots.Children.Count == 0)
        {
            var off = new Ellipse { Width = 10, Height = 10, StrokeThickness = 1 };
            ThemeBrushes.Bind(off, Shape.StrokeProperty, "LsTextSecondaryBrush");
            dots.Children.Add(off);
        }
        AutomationProperties.SetAccessibilityView(dots, AccessibilityView.Raw);

        var row = new Grid { ColumnSpacing = 14, Padding = new Thickness(0, 9, 0, 9), BorderThickness = new Thickness(0, 1, 0, 0) };
        ThemeBrushes.Bind(row, Grid.BorderBrushProperty, "LsDividerBrush");
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        row.Children.Add(iconBox);
        Grid.SetColumn(name, 1);
        row.Children.Add(name);
        Grid.SetColumn(words, 2);
        row.Children.Add(words);
        Grid.SetColumn(dots, 3);
        row.Children.Add(dots);
        AutomationProperties.SetName(row, $"{d.Name}: {look}");
        return row;
    }

    // ------------------------------------------------------------------ master switch

    private void UpdateSwitch()
    {
        _updatingSwitch = true;
        MasterSwitch.IsEnabled = MasterLights.IsAvailable && !_switchBusy;
        MasterSwitch.IsOn = MasterLights.IsOn;
        _updatingSwitch = false;
        ToolTipService.SetToolTip(MasterSwitch, MasterLights.IsAvailable ? null : "No device with lights is connected");
    }

    private async void OnMasterToggled(object sender, RoutedEventArgs e)
    {
        if (_updatingSwitch || _switchBusy)
        {
            return;
        }
        _switchBusy = true;
        MasterSwitch.IsEnabled = false;
        var on = MasterSwitch.IsOn;
        try
        {
            await MasterLights.SetAllAsync(on);
        }
        finally
        {
            _switchBusy = false;
            UpdateSwitch();
        }
        Announce(on ? "Lights on" : "Lights off");
    }

    private MenuFlyout BuildMenu(ProfileSummary scene, int index, int count)
    {
        var name = SceneService.DisplayName(scene);
        var menu = new MenuFlyout();
        var isCurrent = scene.Name == App.Store.ActiveProfile;
        menu.Items.Add(MenuItem("Switch to this scene", Glyphs.Scenes, () => SwitchAsync(scene).SafeFireAndForget("Switch"), enabled: !isCurrent));
        menu.Items.Add(MenuItem("Update with current lighting…", Glyphs.Save, () => UpdateAsync(scene).SafeFireAndForget("Update")));
        if (HasMeta)
        {
            menu.Items.Add(MenuItem("Rename…", "\uE8AC", () => RenameAsync(scene).SafeFireAndForget("Rename")));
            menu.Items.Add(MenuItem("Change icon…", "\uE790", () => ChangeIconAsync(scene).SafeFireAndForget("ChangeIcon")));
            var up = MenuItem("Move up", "\uE70E", () => MoveAsync(scene.Name, -1).SafeFireAndForget("Move"), enabled: index > 0);
            up.KeyboardAcceleratorTextOverride = "Alt+Up";
            var down = MenuItem("Move down", "\uE70D", () => MoveAsync(scene.Name, +1).SafeFireAndForget("Move"), enabled: index < count - 1);
            down.KeyboardAcceleratorTextOverride = "Alt+Down";
            menu.Items.Add(up);
            menu.Items.Add(down);
        }
        menu.Items.Add(new MenuFlyoutSeparator());
        menu.Items.Add(MenuItem("Delete…", "\uE74D", () => DeleteAsync(scene).SafeFireAndForget("Delete")));
        AutomationProperties.SetName(menu, $"Options for {name}");
        return menu;
    }

    private static MenuFlyoutItem MenuItem(string text, string glyph, Action onClick, bool enabled = true)
    {
        var item = new MenuFlyoutItem { Text = text, Icon = new FontIcon { Glyph = glyph }, IsEnabled = enabled };
        item.Click += (_, _) => onClick();
        return item;
    }

    // ------------------------------------------------------------------ helpers

    private ListViewItem? ItemFor(string name) =>
        _list.Items.OfType<ListViewItem>().FirstOrDefault(i => (i.Tag as ProfileSummary)?.Name == name);

    private string? FocusedSceneName()
    {
        for (var n = XamlRoot is null ? null : FocusManager.GetFocusedElement(XamlRoot) as DependencyObject; n is not null; n = VisualTreeHelper.GetParent(n))
        {
            if (n is ListViewItem { Tag: ProfileSummary p })
            {
                return p.Name;
            }
            if (ReferenceEquals(n, _list))
            {
                return null;
            }
        }
        return null;
    }

    private void FocusScene(string name)
    {
        if (ItemFor(name) is { } item)
        {
            _list.ScrollIntoView(item);
            item.Focus(FocusState.Keyboard);
        }
    }

    private void SetBusy(bool busy)
    {
        _busy = busy;
        // No spinner with Windows "Animation effects" off; the disabled buttons show the wait.
        var spin = busy && PreviewTimer.AnimationsEnabled;
        _starterBusy.IsActive = spin;
        _starterBusy.Visibility = spin ? Visibility.Visible : Visibility.Collapsed;
        NewSceneButton.IsEnabled = !busy && App.Connection.IsConnected;
        _starterButton.IsEnabled = !busy && App.Connection.IsConnected;
    }

    private static void Announce(string text) => App.Shell.Announce(text);

    // ------------------------------------------------------------------ actions

    private async Task SwitchAsync(ProfileSummary scene)
    {
        _focusAfterRebuild = scene.Name;
        if (await SceneService.LoadAsync(scene))
        {
            Announce($"Scene {SceneService.DisplayName(scene)} is on");
        }
    }

    private async void OnNewSceneClicked(object sender, RoutedEventArgs e)
    {
        try
        {
            var name = await AskTextAsync("Save current lighting as a scene", "Saves how all your lights look right now.",
                "Scene name", "", "Save");
            if (name is null)
            {
                return;
            }
            SetBusy(true);
            string? saved;
            try
            {
                saved = await SceneService.SaveCurrentAsync(name);
            }
            finally
            {
                SetBusy(false);
            }
            if (saved is not null)
            {
                _focusAfterRebuild = saved;
                Announce($"Saved scene {name}");
            }
        }
        catch (Exception ex)
        {
            AppLog.Error("Saving a new scene", ex);
        }
    }

    private async Task CreateStartersAsync()
    {
        SetBusy(true);
        var n = await SceneService.CreateStarterScenesAsync();
        SetBusy(false);
        if (n > 0)
        {
            // The list appears when the new scenes arrive (profile.changed); focus its first scene then.
            _focusFirstAfterRebuild = true;
            Announce($"Created {n} starter scenes");
        }
    }

    private async Task UpdateAsync(ProfileSummary scene)
    {
        var name = SceneService.DisplayName(scene);
        if (!await ConfirmAsync($"Update {name}?",
                $"{name} will remember how all your lights look right now. The lighting it had before is replaced.", "Update"))
        {
            return;
        }
        try
        {
            // Metadata (name, icon, order) is kept when it is left out on overwrite.
            await App.Connection.RequireClient().SaveProfileAsync(scene.Name, overwrite: true);
            _focusAfterRebuild = scene.Name;
            Announce($"Updated {name}");
        }
        catch (OrlumException ex)
        {
            App.Shell.ShowError($"Couldn't update {name}", ex);
        }
    }

    private async Task RenameAsync(ProfileSummary scene)
    {
        if (!HasMeta)
        {
            return;
        }
        var old = SceneService.DisplayName(scene);
        var name = await AskTextAsync($"Rename {old}", "The new name shows here, in the sidebar and in the tray menu.", "Scene name", old, "Rename");
        if (name is null || name == old)
        {
            return;
        }
        try
        {
            await App.Connection.RequireClient().SetProfileMetaAsync(scene.Name, displayName: name);
            _focusAfterRebuild = scene.Name;
            Announce($"Renamed {old} to {name}");
        }
        catch (OrlumException ex)
        {
            App.Shell.ShowError($"Couldn't rename {old}", ex);
        }
    }

    private async Task ChangeIconAsync(ProfileSummary scene)
    {
        if (!HasMeta)
        {
            return;
        }
        var name = SceneService.DisplayName(scene);
        var grid = new GridView { SelectionMode = ListViewSelectionMode.Single, MaxWidth = 340 };
        AutomationProperties.SetName(grid, "Icons");
        foreach (var id in SceneIcons.All)
        {
            var label = IconLabel(id);
            var item = new GridViewItem
            {
                Content = new FontIcon { Glyph = SceneService.Glyph(id), FontSize = 20 },
                Tag = id,
                Width = 52,
                Height = 52,
            };
            AutomationProperties.SetName(item, label);
            ToolTipService.SetToolTip(item, label);
            grid.Items.Add(item);
            if (id == (scene.Icon ?? SceneIcons.Scene))
            {
                grid.SelectedItem = item;
            }
        }
        var dialog = Dialog($"Icon for {name}", grid, "Use this icon");
        if (await dialog.ShowAsync() != ContentDialogResult.Primary || grid.SelectedItem is not GridViewItem { Tag: string icon } || icon == scene.Icon)
        {
            return;
        }
        try
        {
            await App.Connection.RequireClient().SetProfileMetaAsync(scene.Name, icon: icon);
            _focusAfterRebuild = scene.Name;
            Announce($"{name} now has the {IconLabel(icon).ToLowerInvariant()} icon");
        }
        catch (OrlumException ex)
        {
            App.Shell.ShowError($"Couldn't change the icon of {name}", ex);
        }
    }

    private async Task DeleteAsync(ProfileSummary scene)
    {
        var name = SceneService.DisplayName(scene);
        if (!await ConfirmAsync($"Delete {name}?", "The scene is removed. Your lights stay as they are. This can't be undone.", "Delete"))
        {
            return;
        }
        var scenes = SceneService.Ordered(App.Store.Profiles);
        var at = scenes.ToList().FindIndex(s => s.Name == scene.Name);
        var next = at + 1 < scenes.Count ? scenes[at + 1] : at > 0 ? scenes[at - 1] : null;
        try
        {
            await App.Connection.RequireClient().DeleteProfileAsync(scene.Name);
            _focusAfterRebuild = next?.Name;
            Announce($"Deleted {name}");
            if (next is null)
            {
                DispatcherQueue.TryEnqueue(DispatcherQueuePriority.Low, () => _starterButton.Focus(FocusState.Keyboard));
            }
        }
        catch (OrlumException ex)
        {
            App.Shell.ShowError($"Couldn't delete {name}", ex);
        }
    }

    // ------------------------------------------------------------------ reorder

    private void OnListPreviewKeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key == VirtualKey.Enter && FocusedSceneName() is { } enterName
            && App.Store.Profiles.FirstOrDefault(p => p.Name == enterName) is { } enterScene)
        {
            e.Handled = true;
            SwitchAsync(enterScene).SafeFireAndForget("Switch");
            return;
        }
        if (e.Key is not (VirtualKey.Up or VirtualKey.Down)
            || !InputKeyboardSource.GetKeyStateForCurrentThread(VirtualKey.Menu).HasFlag(CoreVirtualKeyStates.Down))
        {
            return;
        }
        e.Handled = true;
        if (FocusedSceneName() is not { } name)
        {
            return;
        }
        if (!HasMeta)
        {
            Announce("This version of the Orlum service can't change the order of scenes");
            return;
        }
        MoveAsync(name, e.Key == VirtualKey.Up ? -1 : +1).SafeFireAndForget("Move");
    }

    /// <summary>Move a scene one place up or down, write the order and keep focus on it.</summary>
    private async Task MoveAsync(string sceneName, int delta)
    {
        var names = SceneService.Ordered(App.Store.Profiles).Select(s => s.Name).ToList();
        var from = names.IndexOf(sceneName);
        var to = from + delta;
        if (from < 0 || to < 0 || to >= names.Count)
        {
            Announce(delta < 0 ? "Already the first scene" : "Already the last scene");
            return;
        }
        names.RemoveAt(from);
        names.Insert(to, sceneName);

        // Show the move straight away; the refresh after profile.changed confirms it.
        if (ItemFor(sceneName) is { } item)
        {
            _list.Items.Remove(item);
            _list.Items.Insert(to, item);
            DispatcherQueue.TryEnqueue(DispatcherQueuePriority.Low, () => FocusScene(sceneName));
        }
        _focusAfterRebuild = sceneName;
        if (await WriteOrderAsync(names))
        {
            var display = App.Store.Profiles.FirstOrDefault(p => p.Name == sceneName) is { } p ? SceneService.DisplayName(p) : sceneName;
            Announce($"{display} moved to position {to + 1} of {names.Count}");
        }
    }

    private async void OnDragCompleted(ListViewBase sender, DragItemsCompletedEventArgs args)
    {
        if (args.DropResult != Windows.ApplicationModel.DataTransfer.DataPackageOperation.Move || !HasMeta)
        {
            return;
        }
        var names = _list.Items.OfType<ListViewItem>().Select(i => (i.Tag as ProfileSummary)?.Name).OfType<string>().ToList();
        var moved = args.Items.OfType<ListViewItem>().Select(i => (i.Tag as ProfileSummary)?.Name).FirstOrDefault();
        try
        {
            if (await WriteOrderAsync(names) && moved is not null)
            {
                var display = App.Store.Profiles.FirstOrDefault(p => p.Name == moved) is { } p ? SceneService.DisplayName(p) : moved;
                Announce($"{display} moved to position {names.IndexOf(moved) + 1} of {names.Count}");
            }
        }
        catch (Exception ex)
        {
            AppLog.Error("Reordering scenes", ex);
        }
    }

    /// <summary>Give every scene whose position changed the order 10, 20, 30, … (<c>profiles.set_meta</c>).</summary>
    private async Task<bool> WriteOrderAsync(IReadOnlyList<string> names)
    {
        if (!HasMeta)
        {
            return false;
        }
        var byName = App.Store.Profiles.ToDictionary(p => p.Name, StringComparer.Ordinal);
        try
        {
            var client = App.Connection.RequireClient();
            for (var i = 0; i < names.Count; i++)
            {
                var order = (i + 1) * OrderStep;
                if (byName.TryGetValue(names[i], out var p) && p.Order != order)
                {
                    await client.SetProfileMetaAsync(names[i], order: order);
                }
            }
            return true;
        }
        catch (OrlumException ex)
        {
            App.Shell.ShowError("Couldn't change the order of the scenes", ex);
            QueueRebuild();
            return false;
        }
    }

    // ------------------------------------------------------------------ dialogs

    private ContentDialog Dialog(string title, object content, string primary) => new()
    {
        XamlRoot = XamlRoot,
        Title = title,
        Content = content,
        PrimaryButtonText = primary,
        CloseButtonText = "Cancel",
        DefaultButton = ContentDialogButton.Primary,
        RequestedTheme = ActualTheme,
    };

    private async Task<bool> ConfirmAsync(string title, string message, string primary)
    {
        var dialog = Dialog(title, new TextBlock { Text = message, TextWrapping = TextWrapping.Wrap }, primary);
        dialog.DefaultButton = ContentDialogButton.Close;
        return await dialog.ShowAsync() == ContentDialogResult.Primary;
    }

    private async Task<string?> AskTextAsync(string title, string hint, string label, string initial, string primary)
    {
        var box = new TextBox { Text = initial, PlaceholderText = "For example: Movie night", MaxLength = 48, Header = label };
        AutomationProperties.SetName(box, label);
        var content = new StackPanel { Spacing = 8 };
        content.Children.Add(new TextBlock { Text = hint, TextWrapping = TextWrapping.Wrap, Style = (Style)Application.Current.Resources["LsCaptionTextStyle"] });
        content.Children.Add(box);
        var dialog = Dialog(title, content, primary);
        dialog.IsPrimaryButtonEnabled = !string.IsNullOrWhiteSpace(initial);
        box.TextChanged += (_, _) => dialog.IsPrimaryButtonEnabled = !string.IsNullOrWhiteSpace(box.Text);
        dialog.Opened += (_, _) =>
        {
            box.Focus(FocusState.Programmatic);
            box.SelectAll();
        };
        var result = await dialog.ShowAsync();
        return result == ContentDialogResult.Primary && !string.IsNullOrWhiteSpace(box.Text) ? box.Text.Trim() : null;
    }

    private static string IconLabel(string id) => id switch
    {
        SceneIcons.Scene => "Scene",
        SceneIcons.Power => "Power",
        SceneIcons.Work => "Work",
        SceneIcons.Moon => "Moon",
        SceneIcons.Sun => "Sun",
        SceneIcons.Game => "Game",
        SceneIcons.Film => "Film",
        SceneIcons.Music => "Music",
        SceneIcons.Focus => "Focus",
        SceneIcons.Party => "Party",
        SceneIcons.Sleep => "Sleep",
        SceneIcons.Heart => "Heart",
        _ => id,
    };

}
