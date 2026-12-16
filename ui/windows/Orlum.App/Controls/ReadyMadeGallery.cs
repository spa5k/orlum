// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Services;
using Orlum.Client;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace Orlum.App.Controls;

/// <summary>
/// The profiles that come with Orlum and are not in "Your profiles" yet, as tiles with a moving picture. A click adds
/// one and turns it on; "Add all", and "Add only" in a tile's menu, leave the lights alone. Empty, and gone, when all
/// are added or the service has none.
/// </summary>
[System.Diagnostics.CodeAnalysis.SuppressMessage("Design", "CA1001", Justification = "WinUI never disposes controls; the timer stops when this one is unloaded.")]
public sealed partial class ReadyMadeGallery : ContentControl
{
    private readonly GridView _grid = new() { SelectionMode = ListViewSelectionMode.None };
    private readonly Button _addAll = new() { Content = "Add all" };
    private readonly List<LookPicture> _pictures = [];
    private readonly PreviewTimer _timer;
    private string _shown = "";

    /// <param name="use">Add a profile and turn it on.</param>
    /// <param name="add">Add profiles without changing the lights.</param>
    public ReadyMadeGallery(Func<ReadyMadeProfile, Task> use, Func<IReadOnlyList<ReadyMadeProfile>, Task> add)
    {
        IsTabStop = false;
        HorizontalContentAlignment = HorizontalAlignment.Stretch;
        AutomationProperties.SetName(_addAll, "Add all ready-made profiles");
        AutomationProperties.SetHelpText(_addAll, "Your lights stay as they are");
        ToolTipService.SetToolTip(_addAll, "Add them all to your profiles. Your lights stay as they are.");
        _addAll.Click += (_, _) => add(Missing()).SafeFireAndForget("Add all ready-made profiles");
        TileGrid.SetUp(_grid, "Ready-made profiles", () => _pictures);
        _grid.ItemClick += (_, e) =>
        {
            if (e.ClickedItem is FrameworkElement { Tag: ReadyMadeProfile p })
            {
                use(p).SafeFireAndForget("Use ready-made profile");
            }
        };
        Add = add;
        Use = use;

        var panel = new StackPanel();
        panel.Children.Add(new SectionHeader
        {
            Title = "Ready-made profiles",
            Caption = "Choose one to add it to your profiles and turn it on.",
            Action = _addAll,
        });
        panel.Children.Add(_grid);
        Content = panel;
        Visibility = Visibility.Collapsed;
        _timer = new PreviewTimer(this, t => LookPicture.DrawAll(_pictures, t));
    }

    private Func<IReadOnlyList<ReadyMadeProfile>, Task> Add { get; }

    private Func<ReadyMadeProfile, Task> Use { get; }

    /// <summary>The ready-made profiles that are not in the list of profiles.</summary>
    public static List<ReadyMadeProfile> Missing()
    {
        var yours = App.Store.Profiles.Select(p => p.Name).ToHashSet(StringComparer.Ordinal);
        return App.Store.ReadyMadeProfiles.Where(p => !yours.Contains(p.Name)).ToList();
    }

    /// <summary>Whether the buttons and tiles can be used.</summary>
    public void SetReady(bool ready)
    {
        _addAll.IsEnabled = ready;
        _grid.IsEnabled = ready;
    }

    /// <summary>Put keyboard focus on the first tile.</summary>
    public void FocusFirst() => (_grid.Items.FirstOrDefault() as Control)?.Focus(FocusState.Keyboard);

    /// <summary>Show the ones that can be added now.</summary>
    public void Refresh()
    {
        var missing = Missing();
        var shown = string.Join('|', missing.Select(p => p.Name));
        if (shown == _shown)
        {
            return;
        }
        _shown = shown;
        _grid.Items.Clear();
        _pictures.Clear();
        for (var i = 0; i < missing.Count; i++)
        {
            _grid.Items.Add(Tile(missing[i], i, missing.Count));
        }
        Visibility = missing.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
        TileGrid.Fit(_grid, _pictures, _grid.ActualWidth);
        _timer.IsAnimated = _pictures.Any(p => p.IsAnimated);
        _timer.Invalidate();
    }

    private GridViewItem Tile(ReadyMadeProfile p, int index, int count)
    {
        var picture = new LookPicture(p.Source, p.Brightness);
        _pictures.Add(picture);
        var tile = TileGrid.Tile(picture, ProfileService.Glyph(p.Icon), p.DisplayName);
        tile.Tag = p; // what a click on the tile hands over
        var item = new GridViewItem { Content = tile };
        var menu = new MenuFlyout();
        AutomationProperties.SetName(menu, $"Options for {p.DisplayName}");
        menu.Items.Add(MenuItem("Add and turn on", Glyphs.Profiles, () => Use(p).SafeFireAndForget("Use ready-made profile")));
        menu.Items.Add(MenuItem("Add only", Glyphs.Add, () => Add([p]).SafeFireAndForget("Add ready-made profile")));
        item.ContextFlyout = menu;
        ToolTipService.SetToolTip(item, p.Description);
        AutomationProperties.SetName(item, p.DisplayName);
        AutomationProperties.SetHelpText(item, $"{p.Description}. Enter adds it and turns it on. Shift+F10 for more options.");
        AutomationProperties.SetPositionInSet(item, index + 1);
        AutomationProperties.SetSizeOfSet(item, count);
        return item;
    }

    private static MenuFlyoutItem MenuItem(string text, string glyph, Action onClick)
    {
        var item = new MenuFlyoutItem { Text = text, Icon = new FontIcon { Glyph = glyph } };
        item.Click += (_, _) => onClick();
        return item;
    }
}
