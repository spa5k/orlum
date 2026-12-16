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
/// Profiles, laid out like Personalisation › Themes in Windows 11 Settings. At the top, what is on now (the profile, or
/// "Your own look") with its colours and <b>Save</b>; under "Your profiles" the saved profiles as tiles in display order
/// (<see cref="ProfileService.Ordered"/>), each showing the profile's own colours, icon and name, the one that is on
/// ringed and ticked. A click, Enter or Space switches. Each tile's menu (the "…" button, right-click, Shift+F10)
/// holds update with the current look, rename (F2), change icon, move left/right (Alt+arrows, or drag) and delete
/// (Delete; asks first). Without the service's <c>scene_meta</c> capability rename, icon and order are not offered.
/// Below them are the ready-made profiles that are not in the list yet (<see cref="ReadyMadeGallery"/>). A profile that
/// went on only partly says which devices missed it, with Try again. Sections: <c>profiles</c> (focuses the profile that
/// is on; the Ctrl+Shift+S shortcut opens it), <c>ready-made</c>, <c>profile:&lt;name&gt;</c> (search).
/// </summary>
[System.Diagnostics.CodeAnalysis.SuppressMessage("Design", "CA1001", Justification = "WinUI never disposes pages; the timer stops when this one is unloaded.")]
public sealed partial class ProfilesPage : ShellPage
{
    private const double NarrowWidth = 520;

    // What is on now.
    private readonly Card _now = new();
    private readonly Grid _nowGrid = new() { ColumnSpacing = 20, RowSpacing = 12 };
    private readonly Border _nowPreview = new() { Width = 148, Height = 84, CornerRadius = new CornerRadius(6), BorderThickness = new Thickness(1) };
    private readonly TextBlock _nowLabel = UiFactory.Caption("Current profile");
    private readonly TextBlock _nowName = new() { FontSize = 20, FontWeight = Microsoft.UI.Text.FontWeights.SemiBold, TextTrimming = TextTrimming.CharacterEllipsis };
    private readonly TextBlock _nowText = UiFactory.Caption();
    private readonly StackPanel _nowWarn = new() { Orientation = Orientation.Horizontal, Spacing = 8, Margin = new Thickness(0, 6, 0, 0) };
    private readonly TextBlock _nowWarnText = new() { TextWrapping = TextWrapping.Wrap, VerticalAlignment = VerticalAlignment.Center };
    private readonly HyperlinkButton _retry = new() { Content = "Try again", Padding = new Thickness(4, 2, 4, 2) };
    private readonly Button _save = new() { Content = "Save", MinWidth = 96, VerticalAlignment = VerticalAlignment.Center };

    // Saved profiles.
    private readonly SectionHeader _profilesHeader = new() { Title = "Your profiles" };
    private readonly StackPanel _metaNote = new() { Orientation = Orientation.Horizontal, Spacing = 8, Margin = new Thickness(1, 0, 0, 10) };
    private readonly GridView _grid = new()
    {
        // The profile that is on is the selected tile, as the theme in use is in Windows; selecting another (a click,
        // Enter, Space, or a screen reader's Select) switches to it.
        SelectionMode = ListViewSelectionMode.Single,
        SingleSelectionFollowsFocus = false,
    };
    private readonly List<LookPicture> _pictures = [];
    private readonly PreviewTimer _timer;

    // Ready-made profiles that are not in the list yet.
    private readonly ReadyMadeGallery _readyMade;

    private readonly HashSet<DeviceItem> _watched = [];
    private bool _rebuildQueued;
    private bool _nowQueued;
    private bool _busy;
    private bool _rebuilding;
    private string? _switching;
    private DeviceItem? _openStuck;
    private string? _focusAfterRebuild;
    private (string Profile, IReadOnlyList<(string Device, string Why)> Failed)? _partial;

    public ProfilesPage()
    {
        InitializeComponent();
        BuildNow();
        BuildProfiles();
        _readyMade = new ReadyMadeGallery(UseReadyMadeAsync, AddReadyMadeAsync);
        Sections.Children.Add(_now);
        Sections.Children.Add(_profilesHeader);
        Sections.Children.Add(_metaNote);
        Sections.Children.Add(_grid);
        Sections.Children.Add(_readyMade);
        PageLayout.RegisterSection("now", "Current profile", _now);
        PageLayout.RegisterSection("profiles", "Your profiles", _grid);
        PageLayout.RegisterSection("ready-made", "Ready-made profiles", _readyMade);
        _timer = new PreviewTimer(_grid, t => LookPicture.DrawAll(_pictures, t));
        SizeChanged += (_, e) => ArrangeNow(e.NewSize.Width);
    }

    private static bool HasMeta => App.Capabilities.HasProfileMeta;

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
        if (section.StartsWith("profile:", StringComparison.Ordinal))
        {
            var name = section["profile:".Length..];
            if (ItemFor(name) is null)
            {
                _focusAfterRebuild = name;
                return false;
            }
            FocusProfile(name);
            return true;
        }
        if (section == "profiles")
        {
            // Ctrl+Shift+S: focus on the profile that is on (else the first), so arrows and Enter choose at once.
            var profiles = ProfileService.Ordered(App.Store.Profiles);
            var target = profiles.FirstOrDefault(s => s.Name == App.Store.ActiveProfile) ?? (profiles.Count > 0 ? profiles[0] : null);
            if (target is not null && ItemFor(target.Name) is not null)
            {
                FocusProfile(target.Name);
                return true;
            }
            if (target is not null)
            {
                _focusAfterRebuild = target.Name;
                return true;
            }
            _readyMade.FocusFirst();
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
            else if (_partial is { } p && App.Store.Profiles.FirstOrDefault(s => s.Name == p.Profile) is { } profile)
            {
                SwitchAsync(profile).SafeFireAndForget("Retry profile");
            }
        };

        var texts = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
        texts.Children.Add(_nowLabel);
        texts.Children.Add(_nowName);
        texts.Children.Add(_nowText);
        texts.Children.Add(_nowWarn);

        AutomationProperties.SetName(_save, "Save current look as a profile");
        AutomationProperties.SetHelpText(_save, "Saves how all your lights look right now as a new profile");
        ToolTipService.SetToolTip(_save, "Save how all your lights look right now as a profile");
        _save.Click += (_, _) => SaveCurrentAsync().SafeFireAndForget("Save profile");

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
        AutomationProperties.SetName(_now, "Current profile");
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

    private void BuildProfiles()
    {
        _profilesHeader.Caption = "Choose a profile to switch all your lights to it.";
        TileGrid.SetUp(_grid, "Your profiles", () => _pictures);
        _grid.ItemClick += (_, e) =>
        {
            // Also on the profile that is on: it goes on again (on devices that missed it, too).
            if (e.ClickedItem is FrameworkElement { Tag: ProfileSummary profile })
            {
                SwitchAsync(profile).SafeFireAndForget("Switch profile");
            }
        };
        _grid.SelectionChanged += (_, e) =>
        {
            if (!_rebuilding && e.AddedItems.FirstOrDefault() is GridViewItem { Tag: ProfileSummary profile } && profile.Name != App.Store.ActiveProfile)
            {
                SwitchAsync(profile).SafeFireAndForget("Switch profile");
            }
        };
        _grid.DragItemsCompleted += OnDragCompleted;
        _grid.PreviewKeyDown += OnGridPreviewKeyDown;

        var info = new FontIcon { Glyph = Glyphs.Info, FontSize = 14, VerticalAlignment = VerticalAlignment.Top, Margin = new Thickness(0, 1, 0, 0) };
        AutomationProperties.SetAccessibilityView(info, AccessibilityView.Raw);
        var note = UiFactory.Caption("Renaming, icons and putting profiles in order need a newer version of Orlum.");
        note.TextWrapping = TextWrapping.Wrap;
        ThemeBrushes.Bind(note, TextBlock.ForegroundProperty, Res.Brush.TextSecondary);
        _metaNote.Children.Add(info);
        _metaNote.Children.Add(note);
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
        var profile = App.Store.ActiveProfile is { } active ? App.Store.Profiles.FirstOrDefault(p => p.Name == active) : null;

        string name;
        string text;
        List<Color> colours;
        if (profile is not null)
        {
            _nowLabel.Text = "Current profile";
            name = ProfileService.DisplayName(profile);
            colours = ProfileColours(profile);
            text = shown.Count == 0 ? "Lights off" : LookOn(shown, lit);
        }
        else if (all.Count == 0)
        {
            _nowLabel.Text = "Current look";
            name = "No lights yet";
            text = "Profiles need a device with lights. Connect one, or open Devices › Add a device.";
            colours = [];
        }
        else
        {
            _nowLabel.Text = "Current look";
            name = shown.Count == 0 ? "Lights off" : "Your own look";
            text = shown.Count == 0 ? "Save it to have a profile that turns the lights off." : LookOn(shown, lit);
            colours = LookColors.Distinct(shown.SelectMany(d => LookColors.Sample(d.Source, 1f))).Take(6).ToList();
        }
        _nowName.Text = name;
        _nowText.Text = text;
        _nowPreview.Background = LookPicture.Brush(colours, lightsOff: shown.Count == 0 && lit.Count > 0);
        _nowPreview.Child = colours.Count == 0 ? LookPicture.Badge(shown.Count == 0 && lit.Count > 0 ? Glyphs.Power : Glyphs.Profiles, 22) : null;
        ToolTipService.SetToolTip(_nowName, name);
        AutomationProperties.SetName(_now, $"{_nowLabel.Text}: {name}");

        // A profile that went on only partly: which devices missed it, and Try again (or the device, when it is in
        // trouble and trying again won't help).
        var missed = new List<(string Device, string Why)>();
        if (_partial is { } p && profile?.Name == p.Profile)
        {
            missed.AddRange(p.Failed);
        }
        if (profile is not null)
        {
            missed.AddRange(stuck.Where(d => missed.All(m => m.Device != d.Name))
                .Select(d => (d.Name, DeviceNotice.StatusWords(d.Status, d.Kind, d.Id))));
        }
        if (missed.Count > 0)
        {
            var retry = _partial is { } q && profile?.Name == q.Profile && q.Failed.Count > 0;
            _openStuck = !retry && stuck.Count == 1 ? stuck[0] : null;
            _nowWarnText.Text = missed.Count == 1
                ? $"{ProfileWords.NotOn([missed[0].Device])}: {missed[0].Why.ToLowerInvariant()}"
                : ProfileWords.NotOn(missed.Select(m => m.Device).ToList());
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

    // ------------------------------------------------------------------ profiles

    private void Rebuild()
    {
        var profiles = ProfileService.Ordered(App.Store.Profiles);
        var connected = App.Connection.IsConnected;
        var any = profiles.Count > 0;
        _profilesHeader.Visibility = any ? Visibility.Visible : Visibility.Collapsed;
        _grid.Visibility = any ? Visibility.Visible : Visibility.Collapsed;
        _metaNote.Visibility = any && !HasMeta ? Visibility.Visible : Visibility.Collapsed;
        _readyMade.SetReady(connected && !_busy);
        _readyMade.Refresh();
        _grid.IsEnabled = connected;

        var reorder = HasMeta && profiles.Count > 1;
        _grid.CanReorderItems = reorder;
        _grid.CanDragItems = reorder;
        _grid.AllowDrop = reorder;

        var focusedName = _focusAfterRebuild ?? FocusedProfileName();
        _focusAfterRebuild = null;

        _rebuilding = true;
        _grid.Items.Clear();
        _pictures.Clear();
        for (var i = 0; i < profiles.Count; i++)
        {
            _grid.Items.Add(CreateTile(profiles[i], i, profiles.Count));
        }
        _grid.SelectedItem = App.Store.ActiveProfile is { } active ? ItemFor(active) : null;
        _rebuilding = false;
        TileGrid.Fit(_grid, _pictures, _grid.ActualWidth);
        _timer.IsAnimated = _pictures.Any(p => p.IsAnimated);
        _timer.Invalidate();
        UpdateNow();
        if (focusedName is not null && ItemFor(focusedName) is not null)
        {
            DispatcherQueue.TryEnqueue(DispatcherQueuePriority.Low, () => FocusProfile(focusedName));
        }
    }

    private GridViewItem CreateTile(ProfileSummary profile, int index, int count)
    {
        var name = ProfileService.DisplayName(profile);
        var isCurrent = profile.Name == App.Store.ActiveProfile;
        var off = profile.Preview is { LightsOn: false };
        var colours = ProfileColours(profile);
        var glyph = ProfileService.Glyph(profile.Icon);

        // The look itself, moving, when every device shows the same; else the colours in it.
        var picture = profile.Preview is { LightsOn: true, Look: { } same } ? new LookPicture(same.Source, same.Brightness) : new LookPicture(colours, off, glyph);
        _pictures.Add(picture);
        FrameworkElement preview = picture;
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
            layered.Children.Add(picture);
            layered.Children.Add(tick);
            preview = layered;
        }

        var more = new Button
        {
            Content = new FontIcon { Glyph = "", FontSize = 14 },
            Padding = new Thickness(6),
            Background = new SolidColorBrush(Microsoft.UI.Colors.Transparent),
            BorderThickness = new Thickness(0),
            VerticalAlignment = VerticalAlignment.Center,
            IsTabStop = false,
            Flyout = BuildMenu(profile, index, count),
        };
        AutomationProperties.SetName(more, $"More options for {name}");
        ToolTipService.SetToolTip(more, "More options");

        var stack = TileGrid.Tile(preview, glyph, name, more);
        stack.Tag = profile; // what a click on the tile hands over
        var item = new GridViewItem { Content = stack, Tag = profile };
        if (isCurrent)
        {
            // Ringed in the accent colour as well as ticked, also when the keyboard focus is elsewhere.
            ThemeBrushes.Bind(item, Control.BorderBrushProperty, Res.Brush.Accent);
            item.BorderThickness = new Thickness(2);
            stack.Margin = new Thickness(-1);
        }
        item.ContextFlyout = BuildMenu(profile, index, count);
        ToolTipService.SetToolTip(item, name);
        var look = Describe(profile);
        AutomationProperties.SetName(item, isCurrent ? $"{name}, on now" : name);
        AutomationProperties.SetHelpText(item, HasMeta
            ? $"{look}. Enter switches to it. Shift+F10 for more options, F2 renames, Alt+Left or Alt+Right moves it."
            : $"{look}. Enter switches to it. Shift+F10 for more options.");
        AutomationProperties.SetPositionInSet(item, index + 1);
        AutomationProperties.SetSizeOfSet(item, count);
        return item;
    }

    private static List<Color> ProfileColours(ProfileSummary profile) =>
        profile.Preview is { LightsOn: false } ? [] : LookColors.Distinct(ProfileService.PreviewColors(profile, 60)).Take(6).ToList();

    /// <summary>"Warm white, 3 devices", "Lights off", "Several colours, 5 devices" (for screen readers).</summary>
    private static string Describe(ProfileSummary profile)
    {
        string look;
        if (profile.Preview is { LightsOn: false })
        {
            look = "Lights off";
        }
        else
        {
            var names = (profile.Preview?.Colors ?? []).Select(c => ColorNames.Describe(c)).Distinct().ToList();
            look = names.Count switch { 0 => "Profile", 1 => char.ToUpperInvariant(names[0][0]) + names[0][1..], _ => "Several colours" };
        }
        return ProfileWords.Devices(profile.DeviceCount) is { } devices ? $"{look}, {devices}" : look;
    }

    private MenuFlyout BuildMenu(ProfileSummary profile, int index, int count)
    {
        var name = ProfileService.DisplayName(profile);
        var menu = new MenuFlyout();
        var isCurrent = profile.Name == App.Store.ActiveProfile;
        menu.Items.Add(MenuItem(isCurrent ? "Switch to it again" : "Switch to this profile", Glyphs.Profiles, () => SwitchAsync(profile).SafeFireAndForget("Switch")));
        menu.Items.Add(MenuItem("Update with current look…", Glyphs.Save, () => UpdateAsync(profile).SafeFireAndForget("Update")));
        if (HasMeta)
        {
            var rename = MenuItem("Rename…", "", () => RenameAsync(profile).SafeFireAndForget("Rename"));
            rename.KeyboardAcceleratorTextOverride = "F2";
            menu.Items.Add(rename);
            menu.Items.Add(MenuItem("Change icon…", "", () => ChangeIconAsync(profile).SafeFireAndForget("ChangeIcon")));
            if (count > 1)
            {
                menu.Items.Add(new MenuFlyoutSeparator());
                var left = MenuItem("Move left", "", () => MoveAsync(profile.Name, -1).SafeFireAndForget("Move"), enabled: index > 0);
                left.KeyboardAcceleratorTextOverride = "Alt+Left";
                var right = MenuItem("Move right", "", () => MoveAsync(profile.Name, +1).SafeFireAndForget("Move"), enabled: index < count - 1);
                right.KeyboardAcceleratorTextOverride = "Alt+Right";
                menu.Items.Add(left);
                menu.Items.Add(right);
            }
        }
        menu.Items.Add(new MenuFlyoutSeparator());
        var delete = MenuItem("Delete…", "", () => DeleteAsync(profile).SafeFireAndForget("Delete"));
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

    private string? FocusedProfileName()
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

    private void FocusProfile(string name)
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
        _readyMade.SetReady(!busy && App.Connection.IsConnected);
        _save.IsEnabled = !busy && App.Connection.IsConnected;
    }

    private static void Announce(string text) => App.Shell.Announce(text);

    private static string Display(string profileName) =>
        App.Store.Profiles.FirstOrDefault(p => p.Name == profileName) is { } p ? ProfileService.DisplayName(p) : profileName;

    // ------------------------------------------------------------------ actions

    private async Task SwitchAsync(ProfileSummary profile)
    {
        // A click both selects and clicks a tile: switch once.
        if (_switching == profile.Name)
        {
            return;
        }
        _switching = profile.Name;
        _focusAfterRebuild = profile.Name;
        var name = ProfileService.DisplayName(profile);
        IReadOnlyList<(string Device, string Why)>? failed;
        try
        {
            failed = await ProfileService.LoadQuietlyAsync(profile);
        }
        finally
        {
            _switching = null;
        }
        if (failed is null)
        {
            QueueRebuild(); // put the selection back on the profile that is on
            return;
        }
        _partial = failed.Count > 0 ? (profile.Name, failed) : null;
        UpdateNow();
        Announce(failed.Count > 0 ? $"{name} is on. {ProfileWords.NotOn(failed.Select(f => f.Device).ToList())}." : $"{name} is on");
    }

    private async Task SaveCurrentAsync()
    {
        SetBusy(true);
        try
        {
            if (await ProfileNameDialog.SaveCurrentAsync(this) is { } saved)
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

    /// <summary>Add a ready-made profile and switch to it.</summary>
    private async Task UseReadyMadeAsync(ReadyMadeProfile ready)
    {
        SetBusy(true);
        try
        {
            if (await ProfileService.AddReadyMadeAsync([ready]) is not null)
            {
                await SwitchAsync(new ProfileSummary { Name = ready.Name, DisplayName = ready.DisplayName });
            }
        }
        finally
        {
            SetBusy(false);
        }
    }

    private async Task AddReadyMadeAsync(IReadOnlyList<ReadyMadeProfile> ready)
    {
        SetBusy(true);
        try
        {
            if (await ProfileService.AddReadyMadeAsync(ready) is { } n and > 0)
            {
                Announce(n == 1 ? $"Added {ready[0].DisplayName}" : $"Added {n} profiles");
            }
        }
        finally
        {
            SetBusy(false);
        }
    }

    private async Task UpdateAsync(ProfileSummary profile)
    {
        var name = ProfileService.DisplayName(profile);
        if (!await ConfirmAsync($"Update {name}?",
                $"{name} will remember how all your lights look right now, instead of how it looks now.", "Update"))
        {
            return;
        }
        try
        {
            // Metadata (name, icon, order) is kept when it is left out on overwrite.
            await App.Connection.RequireClient().SaveProfileAsync(profile.Name, overwrite: true);
            _focusAfterRebuild = profile.Name;
            Announce($"Updated {name}");
        }
        catch (OrlumException ex)
        {
            App.Shell.ShowError($"Couldn't update {name}", ex);
        }
    }

    private async Task RenameAsync(ProfileSummary profile)
    {
        if (!HasMeta)
        {
            return;
        }
        var old = ProfileService.DisplayName(profile);
        var name = await ProfileNameDialog.AskAsync(this, $"Rename {old}", "The new name shows here, on Home and in the tray menu.", old, "Rename",
            withHeader: true, ProfileNameDialog.Taken.Refuse, except: profile.Name);
        _focusAfterRebuild = profile.Name;
        if (name is null || name == old)
        {
            FocusProfile(profile.Name);
            return;
        }
        try
        {
            await App.Connection.RequireClient().SetProfileMetaAsync(profile.Name, displayName: name);
            Announce($"Renamed {old} to {name}");
        }
        catch (OrlumException ex)
        {
            App.Shell.ShowError($"Couldn't rename {old}", ex);
        }
    }

    private async Task ChangeIconAsync(ProfileSummary profile)
    {
        if (!HasMeta)
        {
            return;
        }
        var name = ProfileService.DisplayName(profile);
        var grid = new GridView { SelectionMode = ListViewSelectionMode.Single, MaxWidth = 340 };
        AutomationProperties.SetName(grid, "Icons");
        foreach (var id in ProfileIcons.All)
        {
            var label = IconLabel(id);
            var item = new GridViewItem
            {
                Content = new FontIcon { Glyph = ProfileService.Glyph(id), FontSize = 20 },
                Tag = id,
                Width = 52,
                Height = 52,
            };
            AutomationProperties.SetName(item, label);
            ToolTipService.SetToolTip(item, label);
            grid.Items.Add(item);
            if (id == (profile.Icon ?? ProfileIcons.Standard))
            {
                grid.SelectedItem = item;
            }
        }
        var dialog = ProfileNameDialog.Create(this, $"Icon for {name}", grid, "Use this icon");
        _focusAfterRebuild = profile.Name;
        if (await dialog.ShowAsync() != ContentDialogResult.Primary || grid.SelectedItem is not GridViewItem { Tag: string icon } || icon == profile.Icon)
        {
            FocusProfile(profile.Name);
            return;
        }
        try
        {
            await App.Connection.RequireClient().SetProfileMetaAsync(profile.Name, icon: icon);
            Announce($"{name} now has the {IconLabel(icon).ToLowerInvariant()} icon");
        }
        catch (OrlumException ex)
        {
            App.Shell.ShowError($"Couldn't change the icon of {name}", ex);
        }
    }

    private async Task DeleteAsync(ProfileSummary profile)
    {
        var name = ProfileService.DisplayName(profile);
        var isCurrent = profile.Name == App.Store.ActiveProfile;
        var message = isCurrent
            ? $"{name} is on now. Your lights stay as they are, but you can't switch back to {name}."
            : $"You can't switch back to {name}. Your lights stay as they are.";
        if (!await ConfirmAsync($"Delete {name}?", message, "Delete"))
        {
            FocusProfile(profile.Name);
            return;
        }
        var profiles = ProfileService.Ordered(App.Store.Profiles);
        var at = profiles.ToList().FindIndex(s => s.Name == profile.Name);
        var next = at + 1 < profiles.Count ? profiles[at + 1] : at > 0 ? profiles[at - 1] : null;
        try
        {
            await App.Connection.RequireClient().DeleteProfileAsync(profile.Name);
            _focusAfterRebuild = next?.Name;
            Announce($"Deleted {name}");
            if (next is null)
            {
                DispatcherQueue.TryEnqueue(DispatcherQueuePriority.Low, _readyMade.FocusFirst);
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
        if (FocusedProfileName() is not { } name || App.Store.Profiles.FirstOrDefault(p => p.Name == name) is not { } profile)
        {
            return;
        }
        var alt = InputKeyboardSource.GetKeyStateForCurrentThread(VirtualKey.Menu).HasFlag(CoreVirtualKeyStates.Down);
        switch (e.Key)
        {
            case VirtualKey.F2 when HasMeta:
                e.Handled = true;
                RenameAsync(profile).SafeFireAndForget("Rename");
                break;
            case VirtualKey.Delete:
                e.Handled = true;
                DeleteAsync(profile).SafeFireAndForget("Delete");
                break;
            case VirtualKey.Left or VirtualKey.Up or VirtualKey.Right or VirtualKey.Down when alt:
                e.Handled = true;
                if (!HasMeta)
                {
                    Announce("This version of Orlum can't change the order of profiles");
                    return;
                }
                MoveAsync(name, e.Key is VirtualKey.Left or VirtualKey.Up ? -1 : +1).SafeFireAndForget("Move");
                break;
        }
    }

    /// <summary>Move a profile one place, write the order and keep focus on it.</summary>
    private async Task MoveAsync(string profileName, int delta)
    {
        var names = ProfileService.Ordered(App.Store.Profiles).Select(s => s.Name).ToList();
        if (ProfileWords.Move(names, profileName, delta) is not { } moved)
        {
            Announce(delta < 0 ? "Already the first profile" : "Already the last profile");
            return;
        }
        var to = moved.IndexOf(profileName);

        // Show the move straight away; the refresh after profile.changed confirms it.
        if (ItemFor(profileName) is { } item)
        {
            _grid.Items.Remove(item);
            _grid.Items.Insert(to, item);
            DispatcherQueue.TryEnqueue(DispatcherQueuePriority.Low, () => FocusProfile(profileName));
        }
        _focusAfterRebuild = profileName;
        if (await WriteOrderAsync(moved))
        {
            Announce($"{Display(profileName)} moved to place {to + 1} of {moved.Count}");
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
            AppLog.Error("Reordering profiles", ex);
        }
    }

    /// <summary>Give every profile whose place changed the order 10, 20, 30, … (<c>profiles.set_meta</c>).</summary>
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
            foreach (var (name, order) in ProfileWords.OrderChanges(names, current))
            {
                await client.SetProfileMetaAsync(name, order: order);
            }
            return true;
        }
        catch (OrlumException ex)
        {
            App.Shell.ShowError("Couldn't change the order of the profiles", ex);
            QueueRebuild();
            return false;
        }
    }

    // ------------------------------------------------------------------ dialogs

    private async Task<bool> ConfirmAsync(string title, string message, string primary)
    {
        var dialog = ProfileNameDialog.Create(this, title, new TextBlock { Text = message, TextWrapping = TextWrapping.Wrap }, primary);
        dialog.DefaultButton = ContentDialogButton.Close;
        return await dialog.ShowAsync() == ContentDialogResult.Primary;
    }

    private static string IconLabel(string id) => id switch
    {
        ProfileIcons.Standard => "Lights",
        ProfileIcons.Power => "Power",
        ProfileIcons.Work => "Work",
        ProfileIcons.Moon => "Moon",
        ProfileIcons.Sun => "Sun",
        ProfileIcons.Game => "Game",
        ProfileIcons.Film => "Film",
        ProfileIcons.Music => "Music",
        ProfileIcons.Focus => "Focus",
        ProfileIcons.Party => "Party",
        ProfileIcons.Sleep => "Sleep",
        ProfileIcons.Heart => "Heart",
        ProfileIcons.Fire => "Fire",
        ProfileIcons.Water => "Water",
        ProfileIcons.Star => "Star",
        ProfileIcons.Leaf => "Leaf",
        ProfileIcons.Cloud => "Cloud",
        _ => id,
    };
}
