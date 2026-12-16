// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using DispatcherQueuePriority = Microsoft.UI.Dispatching.DispatcherQueuePriority;

namespace Orlum.App.Controls;

/// <summary>
/// The picture tiles of the Profiles page (yours and the ready-made ones), like the themes in Windows 11 Settings: a
/// picture with an icon and a name under it, as many in a row as fit.
/// </summary>
public static class TileGrid
{
    public const double MinTileWidth = 176;
    public const double Gap = 8;
    private const double NameRowHeight = 40;

    /// <summary>Make <paramref name="grid"/> a tile grid that grows with its tiles and leaves scrolling to the page.</summary>
    /// <param name="grid">The grid to set up.</param>
    /// <param name="name">Its name for screen readers.</param>
    /// <param name="pictures">The pictures of the tiles in it, whenever it is resized.</param>
    public static void SetUp(GridView grid, string name, Func<IEnumerable<FrameworkElement>> pictures)
    {
        grid.ItemContainerStyle = UiFactory.S(Res.Style.ProfileTileItem);
        grid.Padding = new Thickness(0);
        // The tiles' right gap hangs past the edge, so the last column lines up with the card above.
        grid.Margin = new Thickness(0, 0, -Gap, 0);
        grid.IsSwipeEnabled = false;
        grid.IsItemClickEnabled = true;
        AutomationProperties.SetName(grid, name);
        ScrollViewer.SetVerticalScrollMode(grid, ScrollMode.Disabled);
        ScrollViewer.SetVerticalScrollBarVisibility(grid, ScrollBarVisibility.Disabled);
        grid.SizeChanged += (_, e) => Fit(grid, pictures(), e.NewSize.Width);
        grid.Loaded += (_, _) => Fit(grid, pictures(), grid.ActualWidth);
        if (!PreviewTimer.AnimationsEnabled)
        {
            grid.ItemContainerTransitions = [];
        }
    }

    /// <summary>As many tiles in a row as fit at <see cref="MinTileWidth"/>, sharing the width; pictures keep their shape.</summary>
    public static void Fit(GridView grid, IEnumerable<FrameworkElement> pictures, double width)
    {
        if (width <= 0)
        {
            return;
        }
        if (grid.ItemsPanelRoot is not ItemsWrapGrid panel)
        {
            // The panel exists after the first layout.
            grid.DispatcherQueue.TryEnqueue(DispatcherQueuePriority.Low, () =>
            {
                if (grid.ItemsPanelRoot is ItemsWrapGrid)
                {
                    Fit(grid, pictures, grid.ActualWidth);
                }
            });
            return;
        }
        var cols = Math.Max(1, (int)Math.Floor(width / (MinTileWidth + Gap)));
        var cell = Math.Floor(width / cols);
        var pictureHeight = Math.Round((cell - Gap - 12) * 0.5);
        panel.ItemWidth = cell;
        panel.ItemHeight = pictureHeight + NameRowHeight + 6 + 12 + Gap;
        foreach (var picture in pictures)
        {
            picture.Height = pictureHeight;
        }
    }

    /// <summary>A tile's content: the picture, and under it the icon, the name (up to two lines) and an optional button.</summary>
    public static Grid Tile(FrameworkElement picture, string glyph, string name, Button? more = null)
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
        AutomationProperties.SetAccessibilityView(icon, AccessibilityView.Raw);
        AutomationProperties.SetAccessibilityView(text, AccessibilityView.Raw);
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

        var tile = new Grid { Padding = new Thickness(4) };
        tile.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        tile.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        tile.Children.Add(picture);
        Grid.SetRow(row, 1);
        tile.Children.Add(row);
        return tile;
    }
}
