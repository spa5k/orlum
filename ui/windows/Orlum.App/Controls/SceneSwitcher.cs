// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Collections.Specialized;
using System.ComponentModel;
using Orlum.App.Services;
using Orlum.Client;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Automation.Provider;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using Windows.UI;

namespace Orlum.App.Controls;

/// <summary>A row of small colour dots (scene previews). Decorative: screen readers skip it.</summary>
public sealed partial class ColorDots : StackPanel
{
    public ColorDots()
    {
        Orientation = Orientation.Horizontal;
        Spacing = 4;
        AutomationProperties.SetAccessibilityView(this, AccessibilityView.Raw);
    }

    public void SetColors(IReadOnlyList<Color> colors)
    {
        Children.Clear();
        foreach (var c in colors)
        {
            var dot = new Ellipse
            {
                Width = 8,
                Height = 8,
                Fill = new SolidColorBrush(c),
                StrokeThickness = 1,
            };
            ThemeBrushes.Bind(dot, Shape.StrokeProperty, "LsLedStrokeBrush");
            Children.Add(dot);
        }
        Visibility = colors.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
    }
}

/// <summary>
/// The sidebar scene switcher (design D3, task 3.3): shows the current scene (icon, display name, preview dots),
/// "Custom" with the live colours when the lighting was changed by hand, or "No scenes yet". Activating it opens a
/// list of every scene (current one checked) followed by "Save current as scene…" and "Manage scenes…" (or "Create
/// starter scenes" when there are none). In the collapsed pane (<see cref="IsCompact"/>) it shows only the icon with a
/// tooltip; the list is the same. UI Automation: a button with ExpandCollapse ("Scene, Work, button, collapsed");
/// switching announces the new scene. Disabled while disconnected.
/// </summary>
public sealed partial class SceneSwitcher : Button
{
    public static readonly DependencyProperty IsCompactProperty = DependencyProperty.Register(
        nameof(IsCompact), typeof(bool), typeof(SceneSwitcher), new PropertyMetadata(false, (d, _) => ((SceneSwitcher)d).Refresh()));

    private readonly FontIcon _icon = new() { FontSize = 16 };
    private readonly ProgressRing _busy = new() { Width = 16, Height = 16, IsActive = false, Visibility = Visibility.Collapsed };
    private readonly TextBlock _caption = new() { Text = "Scene" };
    private readonly TextBlock _name = new() { TextTrimming = TextTrimming.CharacterEllipsis };
    private readonly ColorDots _dots = new();
    private readonly FontIcon _chevron = new() { Glyph = Glyphs.ChevronDown, FontSize = 12 };
    private readonly StackPanel _texts = new() { Spacing = 2, VerticalAlignment = VerticalAlignment.Center };
    private readonly Flyout _flyout = new() { Placement = FlyoutPlacementMode.RightEdgeAlignedBottom };
    private readonly ListView _list = new()
    {
        // Single selection marks the current scene (Narrator reads "selected") and lets UI Automation clients pick a
        // scene with SelectionItem.Select. Clicks and Enter/Space arrive as ItemClick and do not move the selection;
        // arrow keys move focus only.
        SelectionMode = ListViewSelectionMode.Single,
        SingleSelectionFollowsFocus = false,
        IsItemClickEnabled = true,
        MaxHeight = 360,
        MinWidth = 260,
    };
    private readonly StackPanel _actions = new() { Spacing = 0 };
    private bool _isOpen;
    private bool _rebuilding;
    private string? _switchingTo;

    public SceneSwitcher()
    {
        HorizontalAlignment = HorizontalAlignment.Stretch;
        HorizontalContentAlignment = HorizontalAlignment.Stretch;
        Padding = new Thickness(12, 8, 12, 8);
        // A quiet card in the expanded pane (so it reads as "current scene", not as one more menu item); bare in the
        // collapsed pane, where it is an icon like the items around it.
        CornerRadius = new CornerRadius(6);
        ApplyChrome();
        ActualThemeChanged += (_, _) => ApplyChrome();
        AccessKey = "S";

        _caption.Style = (Style)Application.Current.Resources["LsSmallTextStyle"];
        ThemeBrushes.Bind(_caption, TextBlock.ForegroundProperty, "LsTextSecondaryBrush");
        _name.Style = (Style)Application.Current.Resources["LsBodyStrongTextStyle"];
        _texts.Children.Add(_caption);
        _texts.Children.Add(_name);
        _texts.Children.Add(_dots);

        var iconHost = new Grid { Width = 20, VerticalAlignment = VerticalAlignment.Center };
        iconHost.Children.Add(_icon);
        iconHost.Children.Add(_busy);
        var grid = new Grid { ColumnSpacing = 12 };
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.Children.Add(iconHost);
        Grid.SetColumn(_texts, 1);
        grid.Children.Add(_texts);
        Grid.SetColumn(_chevron, 2);
        _chevron.VerticalAlignment = VerticalAlignment.Center;
        grid.Children.Add(_chevron);
        foreach (var t in new UIElement[] { _caption, _name, _chevron, _icon })
        {
            AutomationProperties.SetAccessibilityView(t, AccessibilityView.Raw);
        }
        Content = grid;

        var panel = new StackPanel { Spacing = 4 };
        var heading = new TextBlock { Text = "Switch scene", Style = (Style)Application.Current.Resources["LsLabelTextStyle"], Margin = new Thickness(12, 4, 12, 4) };
        AutomationProperties.SetHeadingLevel(heading, AutomationHeadingLevel.Level2);
        panel.Children.Add(heading);
        AutomationProperties.SetName(_list, "Scenes");
        _list.ItemClick += (_, e) => SwitchToAsync(_list.Items.OfType<ListViewItem>()
            .FirstOrDefault(i => ReferenceEquals(i, e.ClickedItem) || ReferenceEquals(i.Content, e.ClickedItem))?.Tag as ProfileSummary)
            .SafeFireAndForget("SwitchTo");
        _list.SelectionChanged += (_, e) =>
        {
            if (!_rebuilding && e.AddedItems.FirstOrDefault() is ListViewItem { Tag: ProfileSummary picked } && picked.Name != App.Store.ActiveProfile)
            {
                SwitchToAsync(picked).SafeFireAndForget("SwitchTo");
            }
        };
        panel.Children.Add(_list);
        var divider = new Border { Height = 1, Margin = new Thickness(0, 4, 0, 4) };
        ThemeBrushes.Bind(divider, Border.BackgroundProperty, "LsDividerBrush");
        panel.Children.Add(divider);
        panel.Children.Add(_actions);
        _flyout.Content = panel;
        _flyout.FlyoutPresenterStyle = FlyoutStyle();
        _flyout.Opening += (_, _) => { RebuildList(); SetOpen(true); };
        _flyout.Opened += (_, _) => FocusListStart();
        _flyout.Closed += (_, _) => SetOpen(false);
        Flyout = _flyout;

        Loaded += (_, _) => Attach();
        Unloaded += (_, _) => Detach();
    }

    /// <summary>Icon-only look for the collapsed navigation pane.</summary>
    public bool IsCompact { get => (bool)GetValue(IsCompactProperty); set => SetValue(IsCompactProperty, value); }

    private void ApplyChrome()
    {
        Background = IsCompact ? new SolidColorBrush(Microsoft.UI.Colors.Transparent) : ThemeBrushes.Resolve(this, "LsCardBrush");
        BorderBrush = ThemeBrushes.Resolve(this, "LsCardStrokeBrush");
        BorderThickness = IsCompact ? new Thickness(0) : new Thickness(1);
    }

    /// <summary>The text Narrator reads after "Scene": the current scene, "Custom" or "No scenes yet".</summary>
    public string CurrentText { get; private set; } = "";

    internal bool IsOpen => _isOpen;

    /// <summary>Open the scene list (Ctrl+Shift+S, or the peer's Expand).</summary>
    public void Open()
    {
        if (IsEnabled)
        {
            Focus(FocusState.Programmatic);
            _flyout.ShowAt(this);
        }
    }

    /// <summary>Close the scene list.</summary>
    public void Close() => _flyout.Hide();

    private void Attach()
    {
        App.Store.Profiles.CollectionChanged += OnProfilesChanged;
        App.Store.PropertyChanged += OnStoreChanged;
        App.Store.Devices.CollectionChanged += OnProfilesChanged;
        App.Connection.PropertyChanged += OnConnectionChanged;
        foreach (var d in App.Store.Devices)
        {
            d.PropertyChanged += OnDeviceChanged;
        }
        Refresh();
    }

    private void Detach()
    {
        App.Store.Profiles.CollectionChanged -= OnProfilesChanged;
        App.Store.PropertyChanged -= OnStoreChanged;
        App.Store.Devices.CollectionChanged -= OnProfilesChanged;
        App.Connection.PropertyChanged -= OnConnectionChanged;
        foreach (var d in App.Store.Devices)
        {
            d.PropertyChanged -= OnDeviceChanged;
        }
    }

    private void OnProfilesChanged(object? sender, NotifyCollectionChangedEventArgs e)
    {
        if (ReferenceEquals(sender, App.Store.Devices))
        {
            foreach (var d in e.OldItems?.OfType<DeviceItem>() ?? [])
            {
                d.PropertyChanged -= OnDeviceChanged;
            }
            foreach (var d in e.NewItems?.OfType<DeviceItem>() ?? [])
            {
                d.PropertyChanged += OnDeviceChanged;
            }
        }
        Refresh();
    }

    private void OnStoreChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName == nameof(LightingStore.ActiveProfile))
        {
            Refresh();
        }
    }

    private void OnDeviceChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName == nameof(DeviceItem.SwatchColor) && App.Store.ActiveProfile is null)
        {
            Refresh();
        }
    }

    private void OnConnectionChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName == nameof(ConnectionService.IsConnected))
        {
            Refresh();
        }
    }

    private ProfileSummary? Current =>
        App.Store.ActiveProfile is { } name ? App.Store.Profiles.FirstOrDefault(p => p.Name == name) : null;

    private void Refresh()
    {
        IsEnabled = App.Connection.IsConnected;
        var scenes = SceneService.Ordered(App.Store.Profiles);
        var current = Current;
        if (current is not null)
        {
            CurrentText = SceneService.DisplayName(current);
            _icon.Glyph = SceneService.Glyph(current.Icon);
            _dots.SetColors(SceneService.PreviewColors(current));
        }
        else if (scenes.Count == 0)
        {
            CurrentText = "No scenes yet";
            _icon.Glyph = Glyphs.Scenes;
            _dots.SetColors([]);
        }
        else
        {
            CurrentText = "Custom";
            _icon.Glyph = Glyphs.Scenes;
            _dots.SetColors(App.Store.Devices.Where(d => d.Zones.Count > 0 && d.IsManaged).Select(d => d.SwatchColor).Take(8).ToList());
        }
        _name.Text = CurrentText;
        _texts.Visibility = IsCompact ? Visibility.Collapsed : Visibility.Visible;
        _chevron.Visibility = IsCompact ? Visibility.Collapsed : Visibility.Visible;
        HorizontalContentAlignment = IsCompact ? HorizontalAlignment.Center : HorizontalAlignment.Stretch;
        Padding = IsCompact ? new Thickness(0, 8, 0, 8) : new Thickness(12, 8, 12, 8);
        ApplyChrome();
        ToolTipService.SetToolTip(this, IsCompact ? $"Scene: {CurrentText}" : null);

        var oldName = AutomationProperties.GetName(this);
        var newName = $"Scene, {CurrentText}";
        AutomationProperties.SetName(this, newName);
        AutomationProperties.SetHelpText(this, "Press to switch scene");
        if (oldName != newName && FrameworkElementAutomationPeer.FromElement(this) is { } peer)
        {
            peer.RaisePropertyChangedEvent(AutomationElementIdentifiers.NameProperty, oldName, newName);
        }
        if (_isOpen)
        {
            RebuildList();
        }
    }

    private void RebuildList()
    {
        _rebuilding = true;
        _list.Items.Clear();
        var current = App.Store.ActiveProfile;
        foreach (var scene in SceneService.Ordered(App.Store.Profiles))
        {
            var isCurrent = scene.Name == current;
            var name = SceneService.DisplayName(scene);
            var check = new FontIcon { Glyph = Glyphs.Check, FontSize = 12, Opacity = isCurrent ? 1 : 0 };
            ThemeBrushes.Bind(check, IconElement.ForegroundProperty, "LsAccentTextBrush");
            var icon = new FontIcon { Glyph = SceneService.Glyph(scene.Icon), FontSize = 16 };
            var dots = new ColorDots();
            dots.SetColors(SceneService.PreviewColors(scene));
            var label = new StackPanel { Spacing = 2, VerticalAlignment = VerticalAlignment.Center };
            label.Children.Add(new TextBlock { Text = name, Style = (Style)Application.Current.Resources[isCurrent ? "LsBodyStrongTextStyle" : "LsBodyTextStyle"] });
            label.Children.Add(dots);
            var row = new Grid { ColumnSpacing = 12, Padding = new Thickness(0, 4, 0, 4) };
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            row.Children.Add(icon);
            Grid.SetColumn(label, 1);
            row.Children.Add(label);
            Grid.SetColumn(check, 2);
            check.VerticalAlignment = VerticalAlignment.Center;
            row.Children.Add(check);
            var item = new ListViewItem { Content = row, Tag = scene };
            AutomationProperties.SetName(item, isCurrent ? $"{name}, current scene" : name);
            _list.Items.Add(item);
            if (isCurrent)
            {
                _list.SelectedItem = item;
            }
        }
        _rebuilding = false;
        _list.Visibility = _list.Items.Count > 0 ? Visibility.Visible : Visibility.Collapsed;

        _actions.Children.Clear();
        if (_list.Items.Count == 0)
        {
            _actions.Children.Add(new TextBlock
            {
                Text = "You haven't saved any scenes yet. A scene remembers how all your lights look.",
                TextWrapping = TextWrapping.Wrap,
                MaxWidth = 260,
                Margin = new Thickness(12, 0, 12, 8),
                Style = (Style)Application.Current.Resources["LsCaptionTextStyle"],
            });
            _actions.Children.Add(ActionButton("Create starter scenes", Glyphs.Add, OnCreateStarter));
        }
        _actions.Children.Add(ActionButton("Save current as scene…", Glyphs.Save, OnSaveCurrent));
        _actions.Children.Add(ActionButton("Manage scenes…", Glyphs.Settings, OnManage));
    }

    private Button ActionButton(string text, string glyph, Action onClick)
    {
        var content = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 12 };
        content.Children.Add(new FontIcon { Glyph = glyph, FontSize = 14 });
        content.Children.Add(new TextBlock { Text = text });
        var b = new Button
        {
            Content = content,
            HorizontalAlignment = HorizontalAlignment.Stretch,
            HorizontalContentAlignment = HorizontalAlignment.Left,
            Background = new SolidColorBrush(Microsoft.UI.Colors.Transparent),
            BorderThickness = new Thickness(0),
            Padding = new Thickness(12, 8, 12, 8),
        };
        AutomationProperties.SetName(b, text.TrimEnd('…'));
        b.Click += (_, _) => onClick();
        return b;
    }

    private void FocusListStart()
    {
        if (_list.Items.Count == 0)
        {
            (_actions.Children.OfType<Button>().FirstOrDefault())?.Focus(FocusState.Programmatic);
            return;
        }
        var index = Math.Max(0, _list.Items.OfType<ListViewItem>().ToList().FindIndex(i => (i.Tag as ProfileSummary)?.Name == App.Store.ActiveProfile));
        if (_list.ContainerFromIndex(index) is ListViewItem container)
        {
            container.Focus(FocusState.Keyboard);
        }
    }

    private async Task SwitchToAsync(ProfileSummary? scene)
    {
        // The items are their own containers; ClickedItem is the item or its content depending on the source.
        _flyout.Hide();
        if (scene is null)
        {
            return;
        }
        // Enter on a list item can raise both ItemClick and SelectionChanged: load (and announce) it once.
        if (_switchingTo == scene.Name)
        {
            return;
        }
        _switchingTo = scene.Name;
        SetBusy(true);
        bool ok;
        try
        {
            ok = await SceneService.LoadAsync(scene);
        }
        finally
        {
            _switchingTo = null;
            SetBusy(false);
        }
        Focus(FocusState.Programmatic);
        if (ok)
        {
            Announce($"Scene {SceneService.DisplayName(scene)} is on");
        }
    }

    /// <summary>Ask for a name and save the current lighting as a scene (also used by the Lighting page).</summary>
    public void SaveCurrentAsScene() => OnSaveCurrent();

    private async void OnSaveCurrent()
    {
        _flyout.Hide();
        try
        {
            var name = await AskSceneNameAsync();
            if (name is null)
            {
                return;
            }
            if (await SceneService.SaveCurrentAsync(name) is not null)
            {
                Announce($"Saved scene {name}");
            }
        }
        catch (Exception ex)
        {
            AppLog.Error("Saving the current scene", ex);
        }
    }

    private async void OnCreateStarter()
    {
        _flyout.Hide();
        SetBusy(true);
        try
        {
            var n = await SceneService.CreateStarterScenesAsync();
            if (n > 0)
            {
                Announce($"Created {n} starter scenes");
            }
        }
        catch (Exception ex)
        {
            AppLog.Error("Creating starter scenes", ex);
        }
        finally
        {
            SetBusy(false);
        }
    }

    private void OnManage()
    {
        _flyout.Hide();
        App.Shell.NavigateTo(new NavRequest(NavKeys.Scenes));
    }

    /// <summary>Ask for a scene name; null when cancelled.</summary>
    private async Task<string?> AskSceneNameAsync()
    {
        var box = new TextBox { PlaceholderText = "For example: Movie night", MaxLength = 48 };
        AutomationProperties.SetName(box, "Scene name");
        var hint = new TextBlock
        {
            Text = "Saves how all your lights look right now.",
            TextWrapping = TextWrapping.Wrap,
            Style = (Style)Application.Current.Resources["LsCaptionTextStyle"],
        };
        var content = new StackPanel { Spacing = 8 };
        content.Children.Add(hint);
        content.Children.Add(box);
        var dialog = new ContentDialog
        {
            XamlRoot = XamlRoot,
            Title = "Save current lighting as a scene",
            Content = content,
            PrimaryButtonText = "Save",
            CloseButtonText = "Cancel",
            DefaultButton = ContentDialogButton.Primary,
            IsPrimaryButtonEnabled = false,
            RequestedTheme = ActualTheme,
        };
        box.TextChanged += (_, _) => dialog.IsPrimaryButtonEnabled = !string.IsNullOrWhiteSpace(box.Text);
        var result = await dialog.ShowAsync();
        return result == ContentDialogResult.Primary && !string.IsNullOrWhiteSpace(box.Text) ? box.Text.Trim() : null;
    }

    private void SetBusy(bool busy)
    {
        // With Windows "Animation effects" off the spinner is not shown; the icon stays and the button is disabled.
        var spin = busy && PreviewTimer.AnimationsEnabled;
        _busy.IsActive = spin;
        _busy.Visibility = spin ? Visibility.Visible : Visibility.Collapsed;
        _icon.Visibility = spin ? Visibility.Collapsed : Visibility.Visible;
    }

    private void SetOpen(bool open)
    {
        if (_isOpen == open)
        {
            return;
        }
        _isOpen = open;
        if (FrameworkElementAutomationPeer.FromElement(this) is { } peer)
        {
            peer.RaisePropertyChangedEvent(ExpandCollapsePatternIdentifiers.ExpandCollapseStateProperty,
                open ? ExpandCollapseState.Collapsed : ExpandCollapseState.Expanded,
                open ? ExpandCollapseState.Expanded : ExpandCollapseState.Collapsed);
        }
    }

    private void Announce(string text) => App.Shell.Announce(text);

    private static Style FlyoutStyle()
    {
        var style = new Style(typeof(FlyoutPresenter));
        style.Setters.Add(new Setter(Control.PaddingProperty, new Thickness(4, 8, 4, 8)));
        style.Setters.Add(new Setter(FrameworkElement.MinWidthProperty, 280.0));
        return style;
    }

    protected override AutomationPeer OnCreateAutomationPeer() => new SceneSwitcherPeer(this);

    private sealed partial class SceneSwitcherPeer(SceneSwitcher owner) : ButtonAutomationPeer(owner), IExpandCollapseProvider
    {
        private SceneSwitcher Switcher => (SceneSwitcher)Owner;

        public ExpandCollapseState ExpandCollapseState => Switcher.IsOpen ? ExpandCollapseState.Expanded : ExpandCollapseState.Collapsed;

        public void Expand() => Switcher.Open();

        public void Collapse() => Switcher.Close();

        protected override object GetPatternCore(PatternInterface patternInterface) =>
            patternInterface == PatternInterface.ExpandCollapse ? this : base.GetPatternCore(patternInterface);

        protected override string GetClassNameCore() => nameof(SceneSwitcher);
    }
}
