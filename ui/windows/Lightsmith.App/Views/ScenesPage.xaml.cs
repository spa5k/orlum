// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using System.Collections.Specialized;
using System.ComponentModel;
using Lightsmith.App.Controls;
using Lightsmith.App.Services;
using Lightsmith.Client;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Input;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Navigation;
using Windows.System;
using DispatcherQueuePriority = Microsoft.UI.Dispatching.DispatcherQueuePriority;
using Windows.UI;
using Windows.UI.Core;

namespace Lightsmith.App.Views;

/// <summary>
/// Scenes (task 4.8, spec "Scenes page"): the scenes in display order (<see cref="SceneService.Ordered"/>) with icon,
/// display name, a preview of their colours and the current one marked. Choosing a scene (click, Enter, Space) switches
/// to it. Each scene's "More options" menu (also the context menu, Shift+F10) offers: switch, update with current
/// lighting (asks first, then <c>profiles.save</c> with <c>overwrite: true</c>), rename and change icon
/// (<c>profiles.set_meta</c>), move up/down, and delete (asks first). Scenes reorder by drag or Alt+Up/Alt+Down; the new
/// order is written as <c>order</c> with <c>profiles.set_meta</c> and announced. Without the daemon's
/// <c>scene_meta</c> capability, rename, icon and reorder are not offered (a note says why) and <c>set_meta</c> is never
/// called. With no scenes the page offers the starter scenes and saving the current lighting.
/// Sections: <c>scenes</c>; <c>scene:&lt;name&gt;</c> selects and focuses that scene (search).
/// </summary>
public sealed partial class ScenesPage : ShellPage
{
    private const int OrderStep = 10;

    private readonly ListView _list = new()
    {
        SelectionMode = ListViewSelectionMode.Single,
        SingleSelectionFollowsFocus = false,
        IsItemClickEnabled = true,
        Padding = new Thickness(0),
    };
    private readonly StackPanel _listSection = new();
    private readonly SectionHeader _listHeader = new() { Title = "Your scenes" };
    private readonly Card _empty = new();
    private readonly Card _metaNote = new();
    private readonly Button _starterButton = new() { Style = (Style)Application.Current.Resources["AccentButtonStyle"] };
    private readonly ProgressRing _starterBusy = new() { Width = 16, Height = 16, IsActive = false, Visibility = Visibility.Collapsed };
    private bool _rebuildQueued;
    private bool _busy;
    private string? _focusAfterRebuild;
    private bool _focusFirstAfterRebuild;
    private string? _selectAfterRebuild;

    public ScenesPage()
    {
        InitializeComponent();
        AutomationProperties.SetName(_list, "Scenes");
        _list.ItemContainerStyle = ItemStyle();
        _list.ItemClick += OnItemClick;
        _list.DragItemsCompleted += OnDragCompleted;
        _list.PreviewKeyDown += OnListPreviewKeyDown;
        BuildStatic();
    }

    private static bool HasMeta => App.Capabilities.HasSceneMeta;

    // ------------------------------------------------------------------ lifetime

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        App.Store.Profiles.CollectionChanged += OnProfilesChanged;
        App.Store.PropertyChanged += OnStoreChanged;
        App.Capabilities.Changed += OnCapabilitiesChanged;
        Rebuild();
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        base.OnNavigatedFrom(e);
        App.Store.Profiles.CollectionChanged -= OnProfilesChanged;
        App.Store.PropertyChanged -= OnStoreChanged;
        App.Capabilities.Changed -= OnCapabilitiesChanged;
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
            Text = "This version of the Lightsmith service can switch, save and delete scenes, but can't rename them, "
                + "change their icons or put them in order. Updating Lightsmith adds these.",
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
        _starterButton.Click += async (_, _) => await CreateStartersAsync();
        var save = new Button { Content = "Save current lighting as a scene" };
        save.Click += (_, _) => OnNewSceneClicked(save, new RoutedEventArgs());
        var buttons = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        buttons.Children.Add(_starterButton);
        buttons.Children.Add(save);
        emptyPanel.Children.Add(buttons);
        _empty.Content = emptyPanel;
        AutomationProperties.SetName(_empty, "No scenes yet");

        _listSection.Children.Add(_listHeader);
        _listSection.Children.Add(_list);

        Sections.Children.Add(_metaNote);
        Sections.Children.Add(_empty);
        Sections.Children.Add(_listSection);
        PageLayout.RegisterSection("scenes", "Your scenes", _listSection);
    }

    private void Rebuild()
    {
        var scenes = SceneService.Ordered(App.Store.Profiles);
        var connected = App.Connection.IsConnected;
        NewSceneButton.IsEnabled = connected && !_busy;
        _metaNote.Visibility = HasMeta || scenes.Count == 0 ? Visibility.Collapsed : Visibility.Visible;
        _empty.Visibility = scenes.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
        _listSection.Visibility = scenes.Count == 0 ? Visibility.Collapsed : Visibility.Visible;
        _starterButton.IsEnabled = connected && !_busy;

        _list.CanReorderItems = HasMeta && scenes.Count > 1;
        _list.CanDragItems = _list.CanReorderItems;
        _list.AllowDrop = _list.CanReorderItems;
        _listHeader.Caption = HasMeta
            ? "Choose a scene to switch to it. Drag a scene, or press Alt+Up or Alt+Down, to change the order."
            : "Choose a scene to switch to it.";

        // Keep keyboard focus on the same scene across the rebuild.
        var focusedName = _focusAfterRebuild ?? FocusedSceneName();
        if (_focusFirstAfterRebuild && scenes.Count > 0)
        {
            focusedName = scenes[0].Name;
            _focusFirstAfterRebuild = false;
        }
        _focusAfterRebuild = null;
        var selectedName = _selectAfterRebuild ?? ((_list.SelectedItem as ListViewItem)?.Tag as ProfileSummary)?.Name;
        _selectAfterRebuild = null;

        _list.Items.Clear();
        for (var i = 0; i < scenes.Count; i++)
        {
            _list.Items.Add(CreateItem(scenes[i], i, scenes.Count));
        }
        if (selectedName is not null && ItemFor(selectedName) is { } selected)
        {
            _list.SelectedItem = selected;
        }
        if (focusedName is not null)
        {
            DispatcherQueue.TryEnqueue(DispatcherQueuePriority.Low, () => FocusScene(focusedName));
        }
    }

    private ListViewItem CreateItem(ProfileSummary scene, int index, int count)
    {
        var name = SceneService.DisplayName(scene);
        var isCurrent = scene.Name == App.Store.ActiveProfile;
        var colors = SceneService.PreviewColors(scene, 60);

        var icon = new FontIcon { Glyph = SceneService.Glyph(scene.Icon), FontSize = 20, VerticalAlignment = VerticalAlignment.Center };
        var title = new TextBlock
        {
            Text = name,
            Style = (Style)Application.Current.Resources["LsBodyStrongTextStyle"],
            TextTrimming = TextTrimming.CharacterEllipsis,
        };
        var titleRow = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        titleRow.Children.Add(title);
        if (isCurrent)
        {
            titleRow.Children.Add(new StatusPill { Text = "On now", Kind = StatusKind.Good });
        }
        var description = Describe(scene);
        var desc = new TextBlock
        {
            Text = description,
            Style = (Style)Application.Current.Resources["LsCaptionTextStyle"],
            Foreground = (Brush)Application.Current.Resources["LsTextSecondaryBrush"],
            TextTrimming = TextTrimming.CharacterEllipsis,
        };
        var texts = new StackPanel { Spacing = 2, VerticalAlignment = VerticalAlignment.Center };
        texts.Children.Add(titleRow);
        texts.Children.Add(desc);

        var preview = new LedStripPreview { Width = 180, VerticalAlignment = VerticalAlignment.Center };
        preview.SetColors(colors.Count > 0 ? colors : [Color.FromArgb(255, 0, 0, 0)]);
        AutomationProperties.SetAccessibilityView(preview, AccessibilityView.Raw);

        var check = new FontIcon
        {
            Glyph = Glyphs.Check,
            FontSize = 14,
            Opacity = isCurrent ? 1 : 0,
            Foreground = (Brush)Application.Current.Resources["LsAccentTextBrush"],
            VerticalAlignment = VerticalAlignment.Center,
        };
        var more = new Button
        {
            Content = new FontIcon { Glyph = "\uE712", FontSize = 14 },
            Padding = new Thickness(8),
            Background = new SolidColorBrush(Microsoft.UI.Colors.Transparent),
            BorderThickness = new Thickness(0),
            VerticalAlignment = VerticalAlignment.Center,
        };
        AutomationProperties.SetName(more, $"More options for {name}");
        ToolTipService.SetToolTip(more, "More options");
        more.Flyout = BuildMenu(scene, index, count);

        foreach (var t in new UIElement[] { icon, title, desc, check })
        {
            AutomationProperties.SetAccessibilityView(t, AccessibilityView.Raw);
        }

        var grid = new Grid { ColumnSpacing = 16, Padding = new Thickness(16, 12, 8, 12) };
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(28) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.Children.Add(icon);
        Grid.SetColumn(texts, 1);
        grid.Children.Add(texts);
        Grid.SetColumn(preview, 2);
        grid.Children.Add(preview);
        Grid.SetColumn(check, 3);
        grid.Children.Add(check);
        Grid.SetColumn(more, 4);
        grid.Children.Add(more);

        var item = new ListViewItem { Content = grid, Tag = scene };
        item.ContextFlyout = BuildMenu(scene, index, count);
        AutomationProperties.SetName(item, isCurrent ? $"{name}, current scene" : name);
        AutomationProperties.SetHelpText(item, HasMeta
            ? $"{description}. Press Enter to switch. Alt+Up or Alt+Down changes the order. Shift+F10 for more options."
            : $"{description}. Press Enter to switch. Shift+F10 for more options.");
        AutomationProperties.SetPositionInSet(item, index + 1);
        AutomationProperties.SetSizeOfSet(item, count);
        return item;
    }

    /// <summary>"Warm white · 3 devices", "Lights off", "Several colours · 5 devices".</summary>
    private static string Describe(ProfileSummary scene)
    {
        var parts = new List<string>();
        var colors = scene.Preview?.Colors ?? [];
        if (scene.Preview is { LightsOn: false })
        {
            parts.Add("Lights off");
        }
        else if (colors.Count > 0)
        {
            var distinct = colors.Select(c => ColorNames.Describe(c)).Distinct().ToList();
            parts.Add(distinct.Count == 1 ? distinct[0] : "Several colours");
        }
        if (scene.DeviceCount is { } n)
        {
            parts.Add(n == 1 ? "1 device" : $"{n} devices");
        }
        return parts.Count == 0 ? "Scene" : string.Join(" · ", parts);
    }

    private MenuFlyout BuildMenu(ProfileSummary scene, int index, int count)
    {
        var name = SceneService.DisplayName(scene);
        var menu = new MenuFlyout();
        var isCurrent = scene.Name == App.Store.ActiveProfile;
        menu.Items.Add(MenuItem("Switch to this scene", Glyphs.Scenes, () => _ = SwitchAsync(scene), enabled: !isCurrent));
        menu.Items.Add(MenuItem("Update with current lighting…", Glyphs.Save, () => _ = UpdateAsync(scene)));
        if (HasMeta)
        {
            menu.Items.Add(MenuItem("Rename…", "\uE8AC", () => _ = RenameAsync(scene)));
            menu.Items.Add(MenuItem("Change icon…", "\uE790", () => _ = ChangeIconAsync(scene)));
            var up = MenuItem("Move up", "\uE70E", () => _ = MoveAsync(scene.Name, -1), enabled: index > 0);
            up.KeyboardAcceleratorTextOverride = "Alt+Up";
            var down = MenuItem("Move down", "\uE70D", () => _ = MoveAsync(scene.Name, +1), enabled: index < count - 1);
            down.KeyboardAcceleratorTextOverride = "Alt+Down";
            menu.Items.Add(up);
            menu.Items.Add(down);
        }
        menu.Items.Add(new MenuFlyoutSeparator());
        menu.Items.Add(MenuItem("Delete…", "\uE74D", () => _ = DeleteAsync(scene)));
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
        _starterBusy.IsActive = busy;
        _starterBusy.Visibility = busy ? Visibility.Visible : Visibility.Collapsed;
        NewSceneButton.IsEnabled = !busy && App.Connection.IsConnected;
        _starterButton.IsEnabled = !busy && App.Connection.IsConnected;
    }

    private static void Announce(string text) => App.Shell.Announce(text);

    // ------------------------------------------------------------------ actions

    private void OnItemClick(object sender, ItemClickEventArgs e)
    {
        var item = _list.Items.OfType<ListViewItem>().FirstOrDefault(i => ReferenceEquals(i, e.ClickedItem) || ReferenceEquals(i.Content, e.ClickedItem));
        if (item?.Tag is ProfileSummary scene)
        {
            _ = SwitchAsync(scene);
        }
    }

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
        var name = await AskTextAsync("Save current lighting as a scene", "Saves how all your lights look right now.",
            "Scene name", "", "Save");
        if (name is null)
        {
            return;
        }
        SetBusy(true);
        var saved = await SceneService.SaveCurrentAsync(name);
        SetBusy(false);
        if (saved is not null)
        {
            _focusAfterRebuild = saved;
            Announce($"Saved scene {name}");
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
        catch (LightsmithException ex)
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
        catch (LightsmithException ex)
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
        catch (LightsmithException ex)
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
        catch (LightsmithException ex)
        {
            App.Shell.ShowError($"Couldn't delete {name}", ex);
        }
    }

    // ------------------------------------------------------------------ reorder

    private void OnListPreviewKeyDown(object sender, KeyRoutedEventArgs e)
    {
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
            Announce("This version of the Lightsmith service can't change the order of scenes");
            return;
        }
        _ = MoveAsync(name, e.Key == VirtualKey.Up ? -1 : +1);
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
        if (await WriteOrderAsync(names) && moved is not null)
        {
            var display = App.Store.Profiles.FirstOrDefault(p => p.Name == moved) is { } p ? SceneService.DisplayName(p) : moved;
            Announce($"{display} moved to position {names.IndexOf(moved) + 1} of {names.Count}");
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
        catch (LightsmithException ex)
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

    /// <summary>Scene rows are cards with a gap between them; the selection outline marks a scene chosen from search.</summary>
    private static Style ItemStyle()
    {
        var style = new Style(typeof(ListViewItem));
        style.Setters.Add(new Setter(MarginProperty, new Thickness(0, 0, 0, 8)));
        style.Setters.Add(new Setter(PaddingProperty, new Thickness(0)));
        style.Setters.Add(new Setter(HorizontalContentAlignmentProperty, HorizontalAlignment.Stretch));
        style.Setters.Add(new Setter(BackgroundProperty, Application.Current.Resources["LsCardBrush"]));
        style.Setters.Add(new Setter(BorderBrushProperty, Application.Current.Resources["LsCardStrokeBrush"]));
        style.Setters.Add(new Setter(BorderThicknessProperty, new Thickness(1)));
        style.Setters.Add(new Setter(CornerRadiusProperty, Application.Current.Resources["LsCardCornerRadius"]));
        return style;
    }
}
