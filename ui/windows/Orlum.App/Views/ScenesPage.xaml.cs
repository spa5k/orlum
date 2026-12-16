// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Collections.Specialized;
using System.ComponentModel;
using Orlum.App.Controls;
using Orlum.App.Services;
using Orlum.Client;
using Microsoft.UI.Input;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Navigation;
using Windows.System;
using Windows.UI;
using Windows.UI.Core;
using DispatcherQueuePriority = Microsoft.UI.Dispatching.DispatcherQueuePriority;

namespace Orlum.App.Views;

/// <summary>
/// Scenes, laid out like Personalisation › Themes in Windows 11 Settings. At the top, what is on now (the scene, or
/// "Your own look") with its colours and <b>Save</b>; under "Your scenes" the saved scenes as tiles in display order
/// (<see cref="SceneService.Ordered"/>), each showing the scene's own colours, icon and name, the one that is on
/// ringed and ticked. A click, Enter or Space switches. Each tile's menu (the "…" button, right-click, Shift+F10)
/// holds update with the current look, rename (F2), change icon, move left/right (Alt+arrows, or drag) and delete
/// (Delete; asks first). Without the service's <c>scene_meta</c> capability rename, icon and order are not offered.
/// With no scenes the page shows the four starter scenes and adds them with one button. A scene that went on only
/// partly says which devices missed it, with Try again. Sections: <c>scenes</c> (focuses the scene that is on; the
/// Ctrl+Shift+S shortcut opens it), <c>scene:&lt;name&gt;</c> (search).
/// </summary>
public sealed partial class ScenesPage : ShellPage
{
    private const double MinTileWidth = 176;
    private const double TileGap = 8;
    private const double NameRowHeight = 40;
    private const double NarrowWidth = 520;
    private static readonly string[] RainbowHex = ["#ff0000", "#ffd000", "#00ff40", "#00c8ff", "#3c3cff", "#ff00d0"];

    // What is on now.
    private readonly Card _now = new();
    private readonly Grid _nowGrid = new() { ColumnSpacing = 20, RowSpacing = 12 };
    private readonly Border _nowPreview = new() { Width = 148, Height = 84, CornerRadius = new CornerRadius(6), BorderThickness = new Thickness(1) };
    private readonly TextBlock _nowLabel = UiFactory.Caption("Current scene");
    private readonly TextBlock _nowName = new() { FontSize = 20, FontWeight = Microsoft.UI.Text.FontWeights.SemiBold, TextTrimming = TextTrimming.CharacterEllipsis };
    private readonly TextBlock _nowText = UiFactory.Caption();
    private readonly StackPanel _nowWarn = new() { Orientation = Orientation.Horizontal, Spacing = 8, Margin = new Thickness(0, 6, 0, 0) };
    private readonly TextBlock _nowWarnText = new() { TextWrapping = TextWrapping.Wrap, VerticalAlignment = VerticalAlignment.Center };
    private readonly HyperlinkButton _retry = new() { Content = "Try again", Padding = new Thickness(4, 2, 4, 2) };
    private readonly Button _save = new() { Content = "Save", MinWidth = 96, VerticalAlignment = VerticalAlignment.Center };

    // Saved scenes.
    private readonly SectionHeader _scenesHeader = new() { Title = "Your scenes" };
    private readonly StackPanel _metaNote = new() { Orientation = Orientation.Horizontal, Spacing = 8, Margin = new Thickness(1, 0, 0, 10) };
    private readonly GridView _grid = new()
    {
        // The scene that is on is the selected tile, as the theme in use is in Windows; selecting another (a click,
        // Enter, Space, or a screen reader's Select) switches to it.
        SelectionMode = ListViewSelectionMode.Single,
        SingleSelectionFollowsFocus = false,
        IsItemClickEnabled = true,
        Padding = new Thickness(0),
        // The tiles' right gap hangs past the edge, so the last column lines up with the card above.
        Margin = new Thickness(0, 0, -TileGap, 0),
        IsSwipeEnabled = false,
    };
    private readonly List<(Border Preview, GridViewItem Item)> _tiles = [];

    // No scenes yet: the starter scenes.
    private readonly StackPanel _starters = new() { Spacing = 12 };
    private readonly Grid _starterTiles = new() { ColumnSpacing = TileGap, RowSpacing = TileGap };
    private readonly List<Border> _starterPreviews = [];
    private readonly Button _starterButton = new() { Style = UiFactory.S("AccentButtonStyle") };
    private readonly ProgressRing _starterBusy = new() { Width = 16, Height = 16, IsActive = false, Visibility = Visibility.Collapsed };

    private readonly HashSet<DeviceItem> _watched = [];
    private bool _rebuildQueued;
    private bool _nowQueued;
    private bool _busy;
    private bool _rebuilding;
    private string? _switching;
    private DeviceItem? _openStuck;
    private string? _focusAfterRebuild;
    private bool _focusFirstAfterRebuild;
    private (string Scene, IReadOnlyList<(string Device, string Why)> Failed)? _partial;

    public ScenesPage()
    {
        InitializeComponent();
        BuildNow();
        BuildScenes();
        BuildStarters();
        Sections.Children.Add(_now);
        Sections.Children.Add(_scenesHeader);
        Sections.Children.Add(_metaNote);
        Sections.Children.Add(_grid);
        Sections.Children.Add(_starters);
        PageLayout.RegisterSection("now", "Current scene", _now);
        PageLayout.RegisterSection("scenes", "Your scenes", _grid);
        SizeChanged += (_, e) => ArrangeNow(e.NewSize.Width);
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
        App.Connection.PropertyChanged += OnConnectionChanged;
        WatchDevices();
        Rebuild();
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        base.OnNavigatedFrom(e);
        App.Store.Profiles.CollectionChanged -= OnProfilesChanged;
        App.Store.PropertyChanged -= OnStoreChanged;
        App.Store.Devices.CollectionChanged -= OnDevicesChanged;
        App.Capabilities.Changed -= OnCapabilitiesChanged;
        App.Connection.PropertyChanged -= OnConnectionChanged;
        foreach (var d in _watched)
        {
            d.PropertyChanged -= OnDeviceChanged;
        }
        _watched.Clear();
    }

    private void OnProfilesChanged(object? sender, NotifyCollectionChangedEventArgs e) => QueueRebuild();

    private void OnCapabilitiesChanged(object? sender, EventArgs e) => QueueRebuild();

    private void OnConnectionChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName == nameof(ConnectionService.IsConnected))
        {
            QueueRebuild();
        }
    }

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
        QueueNow();
    }

    private void OnDeviceChanged(object? sender, PropertyChangedEventArgs e) => QueueNow();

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
        });
    }

    /// <summary>Device state arrives one device at a time: refresh "what is on now" once after the burst.</summary>
    private void QueueNow()
    {
        if (_nowQueued)
        {
            return;
        }
        _nowQueued = true;
        DispatcherQueue.TryEnqueue(DispatcherQueuePriority.Low, () =>
        {
            _nowQueued = false;
            UpdateNow();
        });
    }

    public override bool NavigateToSection(string section)
    {
        if (section.StartsWith("scene:", StringComparison.Ordinal))
        {
            var name = section["scene:".Length..];
            if (ItemFor(name) is null)
            {
                _focusAfterRebuild = name;
                return false;
            }
            FocusScene(name);
            return true;
        }
        if (section == "scenes")
        {
            // Ctrl+Shift+S: focus on the scene that is on (else the first), so arrows and Enter choose at once.
            var scenes = SceneService.Ordered(App.Store.Profiles);
            var target = scenes.FirstOrDefault(s => s.Name == App.Store.ActiveProfile) ?? (scenes.Count > 0 ? scenes[0] : null);
            if (target is not null && ItemFor(target.Name) is not null)
            {
                FocusScene(target.Name);
                return true;
            }
            if (target is not null)
            {
                _focusAfterRebuild = target.Name;
                return true;
            }
            _starterButton.Focus(FocusState.Keyboard);
            return true;
        }
        return base.NavigateToSection(section);
    }

    // ------------------------------------------------------------------ building

    private void BuildNow()
    {
        ThemeBrushes.Bind(_nowPreview, Border.BorderBrushProperty, Res.Brush.CardStroke);
        ThemeBrushes.Bind(_nowLabel, TextBlock.ForegroundProperty, Res.Brush.TextSecondary);
        ThemeBrushes.Bind(_nowText, TextBlock.ForegroundProperty, Res.Brush.TextSecondary);
        _nowText.TextWrapping = TextWrapping.Wrap;
        _nowText.Margin = new Thickness(0, 2, 0, 0);
        AutomationProperties.SetHeadingLevel(_nowName, AutomationHeadingLevel.Level2);
        AutomationProperties.SetAccessibilityView(_nowPreview, AccessibilityView.Raw);

        var warnIcon = new FontIcon { Glyph = Glyphs.Warning, FontSize = 14, VerticalAlignment = VerticalAlignment.Center };
        ThemeBrushes.Bind(warnIcon, IconElement.ForegroundProperty, Res.Brush.Warn);
        AutomationProperties.SetAccessibilityView(warnIcon, AccessibilityView.Raw);
        _nowWarnText.Style = UiFactory.S(Res.TextStyle.Caption);
        AutomationProperties.SetLiveSetting(_nowWarnText, AutomationLiveSetting.Polite);
        _nowWarn.Children.Add(warnIcon);
        _nowWarn.Children.Add(_nowWarnText);
        _nowWarn.Children.Add(_retry);
        _retry.Click += (_, _) =>
        {
            if (_openStuck is { } device)
            {
                App.Shell.OpenDevice(device);
            }
            else if (_partial is { } p && App.Store.Profiles.FirstOrDefault(s => s.Name == p.Scene) is { } scene)
            {
                SwitchAsync(scene).SafeFireAndForget("Retry scene");
            }
        };

        var texts = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
        texts.Children.Add(_nowLabel);
        texts.Children.Add(_nowName);
        texts.Children.Add(_nowText);
        texts.Children.Add(_nowWarn);

        AutomationProperties.SetName(_save, "Save current look as a scene");
        AutomationProperties.SetHelpText(_save, "Saves how all your lights look right now as a new scene");
        ToolTipService.SetToolTip(_save, "Save how all your lights look right now as a scene");
        _save.Click += (_, _) => SaveCurrentAsync().SafeFireAndForget("Save scene");

        _nowGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        _nowGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        _nowGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        _nowGrid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        _nowGrid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        _nowGrid.Children.Add(_nowPreview);
        Grid.SetColumn(texts, 1);
        _nowGrid.Children.Add(texts);
        _nowGrid.Children.Add(_save);
        _now.Content = _nowGrid;
        AutomationProperties.SetName(_now, "Current scene");
        ArrangeNow(1000);
    }

    /// <summary>Save sits at the right; on a narrow window it goes under the words, as Windows does.</summary>
    private void ArrangeNow(double width)
    {
        var narrow = width < NarrowWidth + 120;
        Grid.SetColumn(_save, narrow ? 1 : 2);
        Grid.SetRow(_save, narrow ? 1 : 0);
        _save.HorizontalAlignment = HorizontalAlignment.Left;
        _nowPreview.Width = narrow ? 104 : 148;
        _nowPreview.Height = narrow ? 60 : 84;
        _nowPreview.VerticalAlignment = narrow ? VerticalAlignment.Top : VerticalAlignment.Center;
    }

    private void BuildScenes()
    {
        _scenesHeader.Caption = "Choose a scene to switch all your lights to it.";
        _grid.ItemContainerStyle = UiFactory.S(Res.Style.SceneTileItem);
        AutomationProperties.SetName(_grid, "Your scenes");
        ScrollViewer.SetVerticalScrollMode(_grid, ScrollMode.Disabled);
        ScrollViewer.SetVerticalScrollBarVisibility(_grid, ScrollBarVisibility.Disabled);
        _grid.ItemClick += (_, e) =>
        {
            // Also on the scene that is on: it goes on again (on devices that missed it, too).
            if (e.ClickedItem is FrameworkElement { Tag: ProfileSummary scene })
            {
                SwitchAsync(scene).SafeFireAndForget("Switch scene");
            }
        };
        _grid.SelectionChanged += (_, e) =>
        {
            if (!_rebuilding && e.AddedItems.FirstOrDefault() is GridViewItem { Tag: ProfileSummary scene } && scene.Name != App.Store.ActiveProfile)
            {
                SwitchAsync(scene).SafeFireAndForget("Switch scene");
            }
        };
        _grid.DragItemsCompleted += OnDragCompleted;
        _grid.PreviewKeyDown += OnGridPreviewKeyDown;
        _grid.SizeChanged += (_, e) => SizeTiles(e.NewSize.Width);
        _grid.Loaded += (_, _) => SizeTiles(_grid.ActualWidth);
        if (!PreviewTimer.AnimationsEnabled)
        {
            _grid.ItemContainerTransitions = [];
        }

        var info = new FontIcon { Glyph = Glyphs.Info, FontSize = 14, VerticalAlignment = VerticalAlignment.Top, Margin = new Thickness(0, 1, 0, 0) };
        AutomationProperties.SetAccessibilityView(info, AccessibilityView.Raw);
        var note = UiFactory.Caption("Renaming, icons and putting scenes in order need a newer version of Orlum.");
        note.TextWrapping = TextWrapping.Wrap;
        ThemeBrushes.Bind(note, TextBlock.ForegroundProperty, Res.Brush.TextSecondary);
        _metaNote.Children.Add(info);
        _metaNote.Children.Add(note);
    }

    private void BuildStarters()
    {
        var header = new SectionHeader
        {
            Title = "Your scenes",
            Caption = "A scene remembers how all your lights look, so you can go back to it with one click. Start with these four.",
        };
        _starters.Children.Add(header);
        (string Name, string Icon, Color[] Colours)[] starters =
        [
            ("Lights off", SceneIcons.Power, []),
            ("Work", SceneIcons.Work, [UiFactory.Hex("#fff1dc")]),
            ("Evening", SceneIcons.Moon, [UiFactory.Hex("#ffb05c")]),
            ("Gaming", SceneIcons.Game, [.. RainbowHex.Select(UiFactory.Hex)]),
        ];
        for (var i = 0; i < starters.Length; i++)
        {
            var (name, icon, colours) = starters[i];
            _starterTiles.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            var glyph = SceneService.Glyph(icon);
            var preview = Preview(colours, lightsOff: colours.Length == 0, glyph);
            _starterPreviews.Add(preview);
            var tile = new Border { Padding = new Thickness(4), BorderThickness = new Thickness(1), CornerRadius = (CornerRadius)Application.Current.Resources[Res.Layout.CardCornerRadius] };
            ThemeBrushes.Bind(tile, Border.BackgroundProperty, Res.Brush.Card);
            ThemeBrushes.Bind(tile, Border.BorderBrushProperty, Res.Brush.CardStroke);
            var stack = new StackPanel();
            stack.Children.Add(preview);
            stack.Children.Add(NameRow(glyph, name));
            tile.Child = stack;
            AutomationProperties.SetAccessibilityView(tile, AccessibilityView.Raw);
            Grid.SetColumn(tile, i);
            _starterTiles.Children.Add(tile);
        }
        _starterTiles.SizeChanged += (_, e) => SizeStarters(e.NewSize.Width);
        _starters.Children.Add(_starterTiles);

        var content = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        content.Children.Add(_starterBusy);
        content.Children.Add(new TextBlock { Text = "Add these scenes" });
        _starterButton.Content = content;
        AutomationProperties.SetName(_starterButton, "Add these scenes");
        AutomationProperties.SetHelpText(_starterButton, "Adds Lights off, Work, Evening and Gaming. Your lights stay as they are.");
        _starterButton.Click += (_, _) => CreateStartersAsync().SafeFireAndForget("CreateStarters");
        var hint = UiFactory.Caption("Your lights stay as they are.");
        hint.VerticalAlignment = VerticalAlignment.Center;
        ThemeBrushes.Bind(hint, TextBlock.ForegroundProperty, Res.Brush.TextSecondary);
        var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 12, Margin = new Thickness(0, 4, 0, 0) };
        row.Children.Add(_starterButton);
        row.Children.Add(hint);
        _starters.Children.Add(row);
    }

    // ------------------------------------------------------------------ what is on now

    private void UpdateNow()
    {
        var all = MasterLights.LightingDevices.ToList();
        // A device that is in trouble doesn't show the look; one that is asleep or unplugged takes it when it is back.
        var stuck = all.Where(d => d.Status is DeviceStatus.Error or DeviceStatus.Busy or DeviceStatus.AccessDenied
            && !DeviceWording.IsAsleep(d.Status, d.Kind, d.Id)).ToList();
        var lit = all.Except(stuck).ToList();
        var shown = lit.Where(d => d.Source is not null and not OffSource).ToList();
        var scene = App.Store.ActiveProfile is { } active ? App.Store.Profiles.FirstOrDefault(p => p.Name == active) : null;

        string name;
        string text;
        List<Color> colours;
        if (scene is not null)
        {
            _nowLabel.Text = "Current scene";
            name = SceneService.DisplayName(scene);
            colours = SceneColours(scene);
            text = shown.Count == 0 ? "Lights off" : LookOn(shown, lit);
        }
        else if (all.Count == 0)
        {
            _nowLabel.Text = "Current look";
            name = "No lights yet";
            text = "Scenes need a device with lights. Connect one, or open Devices › Add a device.";
            colours = [];
        }
        else
        {
            _nowLabel.Text = "Current look";
            name = shown.Count == 0 ? "Lights off" : "Your own look";
            text = shown.Count == 0 ? "Save it to have a scene that turns the lights off." : LookOn(shown, lit);
            colours = LookColors.Distinct(shown.SelectMany(d => LookColors.Sample(d.Source, 1f))).Take(6).ToList();
        }
        _nowName.Text = name;
        _nowText.Text = text;
        _nowPreview.Background = PreviewBrush(colours, lightsOff: shown.Count == 0 && lit.Count > 0);
        _nowPreview.Child = colours.Count == 0 ? Badge(shown.Count == 0 && lit.Count > 0 ? Glyphs.Power : Glyphs.Scenes, 22) : null;
        ToolTipService.SetToolTip(_nowName, name);
        AutomationProperties.SetName(_now, $"{_nowLabel.Text}: {name}");

        // A scene that went on only partly: which devices missed it, and Try again (or the device, when it is in
        // trouble and trying again won't help).
        var missed = new List<(string Device, string Why)>();
        if (_partial is { } p && scene?.Name == p.Scene)
        {
            missed.AddRange(p.Failed);
        }
        if (scene is not null)
        {
            missed.AddRange(stuck.Where(d => missed.All(m => m.Device != d.Name))
                .Select(d => (d.Name, DeviceNotice.StatusWords(d.Status, d.Kind, d.Id))));
        }
        if (missed.Count > 0)
        {
            var retry = _partial is { } q && scene?.Name == q.Scene && q.Failed.Count > 0;
            _openStuck = !retry && stuck.Count == 1 ? stuck[0] : null;
            _nowWarnText.Text = missed.Count == 1
                ? $"{SceneWords.NotOn([missed[0].Device])}: {missed[0].Why.ToLowerInvariant()}"
                : SceneWords.NotOn(missed.Select(m => m.Device).ToList());
            ToolTipService.SetToolTip(_nowWarnText, string.Join("\n", missed.Select(m => $"{m.Device}: {m.Why}")));
            _retry.Content = retry ? "Try again" : _openStuck is not null ? "Open device" : "";
            AutomationProperties.SetName(_retry, retry ? $"Switch to {name} again" : _openStuck is { } o ? $"Open {o.Name}" : "");
            _retry.Visibility = retry || _openStuck is not null ? Visibility.Visible : Visibility.Collapsed;
            _nowWarn.Visibility = Visibility.Visible;
        }
        else
        {
            _nowWarn.Visibility = Visibility.Collapsed;
        }

        _save.Visibility = all.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
        _save.IsEnabled = App.Connection.IsConnected && !_busy;
    }

    /// <summary>"Breathing, warm orange on all 3 devices", "Different looks on 2 of 3 devices".</summary>
    private static string LookOn(List<DeviceItem> shown, List<DeviceItem> lit)
    {
        var looks = shown.Select(d => DevicePreview.Describe(d.Source, App.Store.Effects)).Distinct().ToList();
        var on = shown.Count == lit.Count
            ? lit.Count switch { 1 => lit[0].Name, 2 => "both devices", _ => $"all {lit.Count} devices" }
            : $"{shown.Count} of {lit.Count} devices";
        return looks.Count == 1 ? $"{looks[0]} on {on}" : $"Different looks on {on}";
    }

    // ------------------------------------------------------------------ scenes

    private void Rebuild()
    {
        var scenes = SceneService.Ordered(App.Store.Profiles);
        var connected = App.Connection.IsConnected;
        var any = scenes.Count > 0;
        _scenesHeader.Visibility = any ? Visibility.Visible : Visibility.Collapsed;
        _grid.Visibility = any ? Visibility.Visible : Visibility.Collapsed;
        _metaNote.Visibility = any && !HasMeta ? Visibility.Visible : Visibility.Collapsed;
        _starters.Visibility = any ? Visibility.Collapsed : Visibility.Visible;
        _starterButton.IsEnabled = connected && !_busy;
        _grid.IsEnabled = connected;

        var reorder = HasMeta && scenes.Count > 1;
        _grid.CanReorderItems = reorder;
        _grid.CanDragItems = reorder;
        _grid.AllowDrop = reorder;

        var focusedName = _focusAfterRebuild ?? FocusedSceneName();
        if (_focusFirstAfterRebuild && any)
        {
            focusedName = scenes[0].Name;
            _focusFirstAfterRebuild = false;
        }
        _focusAfterRebuild = null;

        _rebuilding = true;
        _grid.Items.Clear();
        _tiles.Clear();
        for (var i = 0; i < scenes.Count; i++)
        {
            _grid.Items.Add(CreateTile(scenes[i], i, scenes.Count));
        }
        _grid.SelectedItem = App.Store.ActiveProfile is { } active ? ItemFor(active) : null;
        _rebuilding = false;
        SizeTiles(_grid.ActualWidth);
        UpdateNow();
        if (focusedName is not null && ItemFor(focusedName) is not null)
        {
            DispatcherQueue.TryEnqueue(DispatcherQueuePriority.Low, () => FocusScene(focusedName));
        }
    }

    private GridViewItem CreateTile(ProfileSummary scene, int index, int count)
    {
        var name = SceneService.DisplayName(scene);
        var isCurrent = scene.Name == App.Store.ActiveProfile;
        var off = scene.Preview is { LightsOn: false };
        var colours = SceneColours(scene);
        var glyph = SceneService.Glyph(scene.Icon);

        var preview = Preview(colours, off, glyph);
        if (isCurrent)
        {
            // The tick Windows puts on the theme in use.
            var tick = new Border
            {
                Width = 22,
                Height = 22,
                CornerRadius = new CornerRadius(11),
                Margin = new Thickness(6),
                HorizontalAlignment = HorizontalAlignment.Right,
                VerticalAlignment = VerticalAlignment.Top,
                Child = new FontIcon { Glyph = Glyphs.Check, FontSize = 12 },
            };
            ThemeBrushes.Bind(tick, Border.BackgroundProperty, Res.Brush.Accent);
            ThemeBrushes.Bind((FontIcon)tick.Child, IconElement.ForegroundProperty, Res.Brush.OnAccent);
            var layered = new Grid();
            var child = preview.Child;
            preview.Child = layered;
            if (child is not null)
            {
                layered.Children.Add(child);
            }
            layered.Children.Add(tick);
        }

        var more = new Button
        {
            Content = new FontIcon { Glyph = "", FontSize = 14 },
            Padding = new Thickness(6),
            Background = new SolidColorBrush(Microsoft.UI.Colors.Transparent),
            BorderThickness = new Thickness(0),
            VerticalAlignment = VerticalAlignment.Center,
            IsTabStop = false,
            Flyout = BuildMenu(scene, index, count),
        };
        AutomationProperties.SetName(more, $"More options for {name}");
        ToolTipService.SetToolTip(more, "More options");

        var stack = new Grid { Padding = new Thickness(4) };
        stack.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        stack.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        stack.Children.Add(preview);
        var nameRow = NameRow(glyph, name, more);
        Grid.SetRow(nameRow, 1);
        stack.Children.Add(nameRow);

        var item = new GridViewItem { Content = stack, Tag = scene };
        if (isCurrent)
        {
            // Ringed in the accent colour as well as ticked, also when the keyboard focus is elsewhere.
            ThemeBrushes.Bind(item, Control.BorderBrushProperty, Res.Brush.Accent);
            item.BorderThickness = new Thickness(2);
            stack.Margin = new Thickness(-1);
        }
        item.ContextFlyout = BuildMenu(scene, index, count);
        ToolTipService.SetToolTip(item, name);
        var look = Describe(scene);
        AutomationProperties.SetName(item, isCurrent ? $"{name}, on now" : name);
        AutomationProperties.SetHelpText(item, HasMeta
            ? $"{look}. Enter switches to it. Shift+F10 for more options, F2 renames, Alt+Left or Alt+Right moves it."
            : $"{look}. Enter switches to it. Shift+F10 for more options.");
        AutomationProperties.SetPositionInSet(item, index + 1);
        AutomationProperties.SetSizeOfSet(item, count);
        _tiles.Add((preview, item));
        return item;
    }

    /// <summary>The icon, the name (up to two lines) and, for a saved scene, its "…" button.</summary>
    private static Grid NameRow(string glyph, string name, Button? more = null)
    {
        var icon = new FontIcon { Glyph = glyph, FontSize = 16, VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(6, 0, 0, 0) };
        var text = new TextBlock
        {
            Text = name,
            Style = UiFactory.S(Res.TextStyle.Body),
            TextWrapping = TextWrapping.Wrap,
            MaxLines = 2,
            TextTrimming = TextTrimming.CharacterEllipsis,
            VerticalAlignment = VerticalAlignment.Center,
            LineHeight = 18,
        };
        var row = new Grid { ColumnSpacing = 10, Height = NameRowHeight, Margin = new Thickness(0, 6, 0, 0) };
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        row.Children.Add(icon);
        Grid.SetColumn(text, 1);
        row.Children.Add(text);
        if (more is not null)
        {
            Grid.SetColumn(more, 2);
            row.Children.Add(more);
        }
        AutomationProperties.SetAccessibilityView(icon, AccessibilityView.Raw);
        AutomationProperties.SetAccessibilityView(text, AccessibilityView.Raw);
        return row;
    }

    /// <summary>The scene's picture: its colours flowing into each other, dark with a power sign when it turns the lights off.</summary>
    private static Border Preview(IReadOnlyList<Color> colours, bool lightsOff, string glyph)
    {
        var b = new Border { CornerRadius = new CornerRadius(4), Height = 96, Background = PreviewBrush(colours, lightsOff) };
        if (colours.Count == 0)
        {
            b.Child = Badge(lightsOff ? Glyphs.Power : glyph, 24);
        }
        AutomationProperties.SetAccessibilityView(b, AccessibilityView.Raw);
        return b;
    }

    private static FontIcon Badge(string glyph, double size) => new()
    {
        Glyph = glyph,
        FontSize = size,
        Foreground = new SolidColorBrush(Color.FromArgb(255, 0x8a, 0x8a, 0x8a)),
        HorizontalAlignment = HorizontalAlignment.Center,
        VerticalAlignment = VerticalAlignment.Center,
    };

    private static Brush PreviewBrush(IReadOnlyList<Color> colours, bool lightsOff)
    {
        if (colours.Count == 0)
        {
            // The same near-black in both themes: lights that are off look dark.
            return new SolidColorBrush(lightsOff ? Color.FromArgb(255, 0x1c, 0x1c, 0x1c) : Color.FromArgb(255, 0x3a, 0x3a, 0x3a));
        }
        var brush = new LinearGradientBrush { StartPoint = new Windows.Foundation.Point(0, 0), EndPoint = new Windows.Foundation.Point(1, 1) };
        if (colours.Count == 1)
        {
            brush.GradientStops.Add(new GradientStop { Color = colours[0], Offset = 0 });
            brush.GradientStops.Add(new GradientStop { Color = Shade(colours[0], 0.55), Offset = 1 });
            return brush;
        }
        for (var i = 0; i < colours.Count; i++)
        {
            brush.GradientStops.Add(new GradientStop { Color = colours[i], Offset = (double)i / (colours.Count - 1) });
        }
        return brush;
    }

    private static Color Shade(Color c, double k) => Color.FromArgb(255, (byte)(c.R * k), (byte)(c.G * k), (byte)(c.B * k));

    private static List<Color> SceneColours(ProfileSummary scene) =>
        scene.Preview is { LightsOn: false } ? [] : LookColors.Distinct(SceneService.PreviewColors(scene, 60)).Take(6).ToList();

    /// <summary>"Warm white, 3 devices", "Lights off", "Several colours, 5 devices" (for screen readers).</summary>
    private static string Describe(ProfileSummary scene)
    {
        string look;
        if (scene.Preview is { LightsOn: false })
        {
            look = "Lights off";
        }
        else
        {
            var names = (scene.Preview?.Colors ?? []).Select(c => ColorNames.Describe(c)).Distinct().ToList();
            look = names.Count switch { 0 => "Scene", 1 => char.ToUpperInvariant(names[0][0]) + names[0][1..], _ => "Several colours" };
        }
        return SceneWords.Devices(scene.DeviceCount) is { } devices ? $"{look}, {devices}" : look;
    }

    /// <summary>As many tiles in a row as fit at <see cref="MinTileWidth"/>, sharing the width; pictures keep their shape.</summary>
    private void SizeTiles(double width)
    {
        if (width <= 0)
        {
            return;
        }
        if (_grid.ItemsPanelRoot is not ItemsWrapGrid panel)
        {
            // The panel exists after the first layout.
            DispatcherQueue.TryEnqueue(DispatcherQueuePriority.Low, () =>
            {
                if (_grid.ItemsPanelRoot is ItemsWrapGrid)
                {
                    SizeTiles(_grid.ActualWidth);
                }
            });
            return;
        }
        var cols = Math.Max(1, (int)Math.Floor(width / (MinTileWidth + TileGap)));
        var cell = Math.Floor(width / cols);
        var pictureHeight = Math.Round((cell - TileGap - 12) * 0.5);
        panel.ItemWidth = cell;
        panel.ItemHeight = pictureHeight + NameRowHeight + 6 + 12 + TileGap;
        foreach (var (preview, _) in _tiles)
        {
            preview.Height = pictureHeight;
        }
    }

    private void SizeStarters(double width)
    {
        // Two by two on a narrow window, else in one row.
        var cols = width < 4 * MinTileWidth ? 2 : 4;
        if (_starterTiles.ColumnDefinitions.Count != cols)
        {
            _starterTiles.ColumnDefinitions.Clear();
            _starterTiles.RowDefinitions.Clear();
            for (var i = 0; i < cols; i++)
            {
                _starterTiles.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            }
            for (var i = 0; i < 4 / cols; i++)
            {
                _starterTiles.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            }
            for (var i = 0; i < _starterTiles.Children.Count; i++)
            {
                Grid.SetColumn((FrameworkElement)_starterTiles.Children[i], i % cols);
                Grid.SetRow((FrameworkElement)_starterTiles.Children[i], i / cols);
            }
        }
        var cell = (width - (cols - 1) * TileGap) / cols;
        foreach (var p in _starterPreviews)
        {
            p.Height = Math.Round((cell - 10) * 0.5);
        }
    }

    private MenuFlyout BuildMenu(ProfileSummary scene, int index, int count)
    {
        var name = SceneService.DisplayName(scene);
        var menu = new MenuFlyout();
        var isCurrent = scene.Name == App.Store.ActiveProfile;
        menu.Items.Add(MenuItem(isCurrent ? "Switch to it again" : "Switch to this scene", Glyphs.Scenes, () => SwitchAsync(scene).SafeFireAndForget("Switch")));
        menu.Items.Add(MenuItem("Update with current look…", Glyphs.Save, () => UpdateAsync(scene).SafeFireAndForget("Update")));
        if (HasMeta)
        {
            var rename = MenuItem("Rename…", "", () => RenameAsync(scene).SafeFireAndForget("Rename"));
            rename.KeyboardAcceleratorTextOverride = "F2";
            menu.Items.Add(rename);
            menu.Items.Add(MenuItem("Change icon…", "", () => ChangeIconAsync(scene).SafeFireAndForget("ChangeIcon")));
            if (count > 1)
            {
                menu.Items.Add(new MenuFlyoutSeparator());
                var left = MenuItem("Move left", "", () => MoveAsync(scene.Name, -1).SafeFireAndForget("Move"), enabled: index > 0);
                left.KeyboardAcceleratorTextOverride = "Alt+Left";
                var right = MenuItem("Move right", "", () => MoveAsync(scene.Name, +1).SafeFireAndForget("Move"), enabled: index < count - 1);
                right.KeyboardAcceleratorTextOverride = "Alt+Right";
                menu.Items.Add(left);
                menu.Items.Add(right);
            }
        }
        menu.Items.Add(new MenuFlyoutSeparator());
        var delete = MenuItem("Delete…", "", () => DeleteAsync(scene).SafeFireAndForget("Delete"));
        delete.KeyboardAcceleratorTextOverride = "Delete";
        menu.Items.Add(delete);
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

    private GridViewItem? ItemFor(string name) =>
        _grid.Items.OfType<GridViewItem>().FirstOrDefault(i => (i.Tag as ProfileSummary)?.Name == name);

    private string? FocusedSceneName()
    {
        for (var n = XamlRoot is null ? null : FocusManager.GetFocusedElement(XamlRoot) as DependencyObject; n is not null; n = VisualTreeHelper.GetParent(n))
        {
            if (n is GridViewItem { Tag: ProfileSummary p })
            {
                return p.Name;
            }
            if (ReferenceEquals(n, _grid))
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
            item.StartBringIntoView(new BringIntoViewOptions { AnimationDesired = false });
            if (!item.Focus(FocusState.Keyboard))
            {
                // Not laid out yet (just navigated): try again once it is.
                DispatcherQueue.TryEnqueue(DispatcherQueuePriority.Low, () => ItemFor(name)?.Focus(FocusState.Keyboard));
            }
        }
    }

    private void SetBusy(bool busy)
    {
        _busy = busy;
        // No spinner with Windows "Animation effects" off; the disabled buttons show the wait.
        var spin = busy && PreviewTimer.AnimationsEnabled;
        _starterBusy.IsActive = spin;
        _starterBusy.Visibility = spin ? Visibility.Visible : Visibility.Collapsed;
        _starterButton.IsEnabled = !busy && App.Connection.IsConnected;
        _save.IsEnabled = !busy && App.Connection.IsConnected;
    }

    private static void Announce(string text) => App.Shell.Announce(text);

    private static string Display(string sceneName) =>
        App.Store.Profiles.FirstOrDefault(p => p.Name == sceneName) is { } p ? SceneService.DisplayName(p) : sceneName;

    // ------------------------------------------------------------------ actions

    private async Task SwitchAsync(ProfileSummary scene)
    {
        // A click both selects and clicks a tile: switch once.
        if (_switching == scene.Name)
        {
            return;
        }
        _switching = scene.Name;
        _focusAfterRebuild = scene.Name;
        var name = SceneService.DisplayName(scene);
        IReadOnlyList<(string Device, string Why)>? failed;
        try
        {
            failed = await SceneService.LoadQuietlyAsync(scene);
        }
        finally
        {
            _switching = null;
        }
        if (failed is null)
        {
            QueueRebuild(); // put the selection back on the scene that is on
            return;
        }
        _partial = failed.Count > 0 ? (scene.Name, failed) : null;
        UpdateNow();
        Announce(failed.Count > 0 ? $"{name} is on. {SceneWords.NotOn(failed.Select(f => f.Device).ToList())}." : $"{name} is on");
    }

    private async Task SaveCurrentAsync()
    {
        SetBusy(true);
        try
        {
            if (await SceneNameDialog.SaveCurrentAsync(this) is { } saved)
            {
                _focusAfterRebuild = saved;
                Announce($"Saved {Display(saved)}");
            }
        }
        finally
        {
            SetBusy(false);
        }
    }

    private async Task CreateStartersAsync()
    {
        SetBusy(true);
        var n = await SceneService.CreateStarterScenesAsync();
        SetBusy(false);
        if (n > 0)
        {
            // The tiles appear when the new scenes arrive (profile.changed); focus the first one then.
            _focusFirstAfterRebuild = true;
            Announce(n == 1 ? "Added 1 scene" : $"Added {n} scenes");
        }
    }

    private async Task UpdateAsync(ProfileSummary scene)
    {
        var name = SceneService.DisplayName(scene);
        if (!await ConfirmAsync($"Update {name}?",
                $"{name} will remember how all your lights look right now, instead of how it looks now.", "Update"))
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
        var name = await SceneNameDialog.AskAsync(this, $"Rename {old}", "The new name shows here, on Home and in the tray menu.", old, "Rename",
            withHeader: true, SceneNameDialog.Taken.Refuse, except: scene.Name);
        _focusAfterRebuild = scene.Name;
        if (name is null || name == old)
        {
            FocusScene(scene.Name);
            return;
        }
        try
        {
            await App.Connection.RequireClient().SetProfileMetaAsync(scene.Name, displayName: name);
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
        var dialog = SceneNameDialog.Create(this, $"Icon for {name}", grid, "Use this icon");
        _focusAfterRebuild = scene.Name;
        if (await dialog.ShowAsync() != ContentDialogResult.Primary || grid.SelectedItem is not GridViewItem { Tag: string icon } || icon == scene.Icon)
        {
            FocusScene(scene.Name);
            return;
        }
        try
        {
            await App.Connection.RequireClient().SetProfileMetaAsync(scene.Name, icon: icon);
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
        var isCurrent = scene.Name == App.Store.ActiveProfile;
        var message = isCurrent
            ? $"{name} is on now. Your lights stay as they are, but you can't switch back to {name}."
            : $"You can't switch back to {name}. Your lights stay as they are.";
        if (!await ConfirmAsync($"Delete {name}?", message, "Delete"))
        {
            FocusScene(scene.Name);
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

    // ------------------------------------------------------------------ keyboard and reorder

    private void OnGridPreviewKeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (FocusedSceneName() is not { } name || App.Store.Profiles.FirstOrDefault(p => p.Name == name) is not { } scene)
        {
            return;
        }
        var alt = InputKeyboardSource.GetKeyStateForCurrentThread(VirtualKey.Menu).HasFlag(CoreVirtualKeyStates.Down);
        switch (e.Key)
        {
            case VirtualKey.F2 when HasMeta:
                e.Handled = true;
                RenameAsync(scene).SafeFireAndForget("Rename");
                break;
            case VirtualKey.Delete:
                e.Handled = true;
                DeleteAsync(scene).SafeFireAndForget("Delete");
                break;
            case VirtualKey.Left or VirtualKey.Up or VirtualKey.Right or VirtualKey.Down when alt:
                e.Handled = true;
                if (!HasMeta)
                {
                    Announce("This version of Orlum can't change the order of scenes");
                    return;
                }
                MoveAsync(name, e.Key is VirtualKey.Left or VirtualKey.Up ? -1 : +1).SafeFireAndForget("Move");
                break;
        }
    }

    /// <summary>Move a scene one place, write the order and keep focus on it.</summary>
    private async Task MoveAsync(string sceneName, int delta)
    {
        var names = SceneService.Ordered(App.Store.Profiles).Select(s => s.Name).ToList();
        if (SceneWords.Move(names, sceneName, delta) is not { } moved)
        {
            Announce(delta < 0 ? "Already the first scene" : "Already the last scene");
            return;
        }
        var to = moved.IndexOf(sceneName);

        // Show the move straight away; the refresh after profile.changed confirms it.
        if (ItemFor(sceneName) is { } item)
        {
            _grid.Items.Remove(item);
            _grid.Items.Insert(to, item);
            DispatcherQueue.TryEnqueue(DispatcherQueuePriority.Low, () => FocusScene(sceneName));
        }
        _focusAfterRebuild = sceneName;
        if (await WriteOrderAsync(moved))
        {
            Announce($"{Display(sceneName)} moved to place {to + 1} of {moved.Count}");
        }
    }

    private async void OnDragCompleted(ListViewBase sender, DragItemsCompletedEventArgs args)
    {
        if (args.DropResult != Windows.ApplicationModel.DataTransfer.DataPackageOperation.Move || !HasMeta)
        {
            return;
        }
        var names = _grid.Items.OfType<GridViewItem>().Select(i => (i.Tag as ProfileSummary)?.Name).OfType<string>().ToList();
        var moved = args.Items.OfType<GridViewItem>().Select(i => (i.Tag as ProfileSummary)?.Name).FirstOrDefault();
        try
        {
            _focusAfterRebuild = moved;
            if (await WriteOrderAsync(names) && moved is not null)
            {
                Announce($"{Display(moved)} moved to place {names.IndexOf(moved) + 1} of {names.Count}");
            }
        }
        catch (Exception ex)
        {
            AppLog.Error("Reordering scenes", ex);
        }
    }

    /// <summary>Give every scene whose place changed the order 10, 20, 30, … (<c>profiles.set_meta</c>).</summary>
    private async Task<bool> WriteOrderAsync(IReadOnlyList<string> names)
    {
        if (!HasMeta)
        {
            return false;
        }
        var current = App.Store.Profiles.ToDictionary(p => p.Name, p => p.Order, StringComparer.Ordinal);
        try
        {
            var client = App.Connection.RequireClient();
            foreach (var (name, order) in SceneWords.OrderChanges(names, current))
            {
                await client.SetProfileMetaAsync(name, order: order);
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

    private async Task<bool> ConfirmAsync(string title, string message, string primary)
    {
        var dialog = SceneNameDialog.Create(this, title, new TextBlock { Text = message, TextWrapping = TextWrapping.Wrap }, primary);
        dialog.DefaultButton = ContentDialogButton.Close;
        return await dialog.ShowAsync() == ContentDialogResult.Primary;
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
