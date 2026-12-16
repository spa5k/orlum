// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Globalization;
using Orlum.App.Controls;
using Orlum.App.Models;
using Orlum.App.Services;
using Orlum.App.Views.Sections;
using Orlum.Client;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Media;

namespace Orlum.App.Views.DevicePanels;

/// <summary>
/// The Mouse page layout (design sample "Mouse B+C"): the picture in the middle with its callouts; under it, the part
/// chosen on the picture (a button's actions as tiles, or the pointer speed) and the other settings, beside a panel
/// with the battery, the mouse's lights (switch, quick colours, brightness) and what the mouse is. Buttons can also be
/// chosen from a list, so every button is reachable without the picture. The full lighting section stays at the end
/// of the page ("More lighting options").
/// </summary>
internal sealed class MousePanel : DevicePanel
{
    private const string SideGridCallout = "side-grid";
    private const int FirstSideButton = 4;

    private SectionBindings _partBindings = new();
    private TextBlock? _partTitle;
    private TextBlock? _partCaption;
    private ComboBox? _partPicker;
    private ContentControl? _partBody;
    private bool _partPickerUpdating;
    private DeviceSidePanel? _side;

    public MousePanel(DevicePanelContext context)
        : base(context)
    {
    }

    /// <summary>The mouse always puts the status in the header and the name in the subtitle.</summary>
    public override bool UsesHeaderChrome => true;

    public override bool ShowsArtHint => Art.ShowCallouts && MouseParts().Count > 0;

    /// <summary>
    /// Art for the type of mouse, from the buttons it reports: up to 3 is a basic mouse, 9 or more an MMO mouse with
    /// a side grid, anything between (or a mouse that doesn't say) a gaming mouse with thumb buttons. A mouse with its
    /// own picture in the catalog keeps it.
    /// </summary>
    public override string? CatalogShape(CatalogDevice catalog) => MouseButtonCount() switch
    {
        0 => "shapes/mouse-gaming",
        <= 3 => "shapes/mouse-basic",
        >= 9 => "shapes/mouse-mmo",
        _ => "shapes/mouse-gaming",
    };

    /// <summary>Buttons the mouse reports (<c>buttons.&lt;n&gt;.action</c>).</summary>
    private int MouseButtonCount() =>
        !App.Capabilities.HasProperties ? 0 : App.Properties.GetSpecs(Device.Id).Count(p => PropertyIds.IsButtonAction(p.Id));

    /// <summary>True when the picture has one label for the whole side grid (an MMO mouse).</summary>
    private bool HasSideGrid => Art.Device?.Callouts.Any(c => c.Id == SideGridCallout) == true;

    private static int ButtonNumber(string binds) =>
        binds.StartsWith("buttons.", StringComparison.Ordinal) && int.TryParse(binds["buttons.".Length..], NumberStyles.Integer, CultureInfo.InvariantCulture, out var n) ? n : 0;

    protected override bool Build(DevicePagePlan plan)
    {
        Art.ShowCallouts = true;
        var device = Device;
        var left = new StackPanel();
        var lightingAtEnd = (BuiltSection?)null;

        var parts = MouseParts();
        if (parts.Count > 0)
        {
            var card = BuildPartCard(parts);
            left.Children.Add(card);
            Context.Register("buttons", "Buttons", card);
        }
        foreach (var section in plan.Sections)
        {
            switch (section.Kind)
            {
                case DeviceSectionKind.Buttons or DeviceSectionKind.Battery:
                    continue; // the part card and the side panel show these
                case DeviceSectionKind.Lighting:
                    lightingAtEnd = new BuiltSection("lighting", "Lighting", Context.CreateLighting().Element);
                    continue;
            }
            foreach (var built in PropertySections.Build(section, device.Id, Kind, Context.Bindings))
            {
                Context.AddTo(left, built);
            }
        }
        if (lightingAtEnd is not null)
        {
            Context.AddTo(left, lightingAtEnd);
        }

        _side = new DeviceSidePanel(Context, () => Context.Layout.BringSectionIntoView("lighting"));
        Context.Sections.Children.Add(UiFactory.SideBySide(left, _side.Element));

        var remembered = Context.Memory.MousePart;
        SelectPart(remembered is not null && parts.Any(p => p.Binds == remembered) ? remembered : parts.FirstOrDefault().Binds);
        UpdateLook();
        return true;
    }

    public override void UpdateLook() => _side?.Update();

    /// <summary>The side grid's label says how many buttons it has, not what the first one does.</summary>
    public override void AddCalloutValues(Dictionary<string, string?> values)
    {
        if (Art.Device?.Callouts.FirstOrDefault(c => c.Id == SideGridCallout) is { Binds: { } binds } && values.ContainsKey(binds))
        {
            var side = MouseParts().Count(p => ButtonNumber(p.Binds) >= FirstSideButton);
            values[binds] = side == 1 ? "1 button" : $"{side} buttons";
        }
    }

    /// <summary>A part chosen on the picture: the card is right under it, so no scrolling away from it.</summary>
    public override bool SelectFromPicture(string binds)
    {
        if (binds.StartsWith("zone:", StringComparison.Ordinal) || _partBody is null)
        {
            return false;
        }
        SelectPart(binds);
        return true;
    }

    /// <summary>Parts that can be chosen: every button action, then the pointer speed.</summary>
    private List<(string Binds, string Title, PropertyEntry Entry)> MouseParts()
    {
        var result = new List<(string, string, PropertyEntry)>();
        if (!App.Capabilities.HasProperties)
        {
            return result;
        }
        foreach (var e in App.Properties.GetDeviceEntries(Device.Id).Where(e => PropertyIds.IsButtonAction(e.Id) && e.Spec.IsWritable).OrderBy(e => e.Id, StringComparer.Ordinal))
        {
            var binds = e.Id[..e.Id.LastIndexOf('.')];
            result.Add((binds, PartTitle(binds, e), e));
        }
        if (App.Properties.GetEntry(Device.Id, PropertyIds.PointerDpi) is { Spec.IsWritable: true } dpi)
        {
            result.Add((PropertyIds.PointerDpi, PartTitle(PropertyIds.PointerDpi, dpi), dpi));
        }
        return result;
    }

    /// <summary>The picture's name for a part ("Forward button"), else the device's label ("Side button 3").</summary>
    private string PartTitle(string binds, PropertyEntry entry) =>
        Art.Device?.Callouts.FirstOrDefault(c => c.Binds == binds && c.Id != SideGridCallout)?.Label is { Length: > 0 } label
            ? label.Replace(" (DPI)", "", StringComparison.Ordinal)
            : PropertySections.Describe(entry.Spec, Kind).Title;

    private Border BuildPartCard(List<(string Binds, string Title, PropertyEntry Entry)> parts)
    {
        var label = UiFactory.SmallLabel("CHOSEN ON THE PICTURE");
        AutomationProperties.SetAccessibilityView(label, AccessibilityView.Raw);
        _partTitle = new TextBlock { FontSize = 18, FontWeight = Microsoft.UI.Text.FontWeights.SemiBold, Margin = new Thickness(0, 2, 0, 0) };
        AutomationProperties.SetHeadingLevel(_partTitle, AutomationHeadingLevel.Level2);
        _partCaption = UiFactory.Caption();
        _partCaption.TextWrapping = TextWrapping.Wrap;
        _partPicker = new ComboBox { MinWidth = 180, VerticalAlignment = VerticalAlignment.Top };
        AutomationProperties.SetName(_partPicker, "Part of the mouse");
        ToolTipService.SetToolTip(_partPicker, "Choose a part of the mouse");
        foreach (var p in parts)
        {
            _partPicker.Items.Add(new ComboBoxItem { Content = p.Title, Tag = p.Binds });
        }
        _partPicker.SelectionChanged += (_, _) =>
        {
            if (!_partPickerUpdating && _partPicker.SelectedItem is ComboBoxItem { Tag: string binds })
            {
                SelectPart(binds);
            }
        };
        var texts = new StackPanel();
        texts.Children.Add(label);
        texts.Children.Add(_partTitle);
        texts.Children.Add(_partCaption);
        var head = new Grid { ColumnSpacing = 12 };
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        head.Children.Add(texts);
        Grid.SetColumn(_partPicker, 1);
        head.Children.Add(_partPicker);
        _partBody = new ContentControl { HorizontalContentAlignment = HorizontalAlignment.Stretch, HorizontalAlignment = HorizontalAlignment.Stretch, Margin = new Thickness(0, 14, 0, 0), IsTabStop = false };
        var panel = new StackPanel();
        panel.Children.Add(head);
        panel.Children.Add(_partBody);
        var card = UiFactory.Surface(panel, new Thickness(20, 18, 20, 20));
        AutomationProperties.SetName(card, "Buttons");
        return card;
    }

    /// <summary>Show a part's settings under the picture and mark it on the picture.</summary>
    private void SelectPart(string? binds)
    {
        if (_partBody is null || _partTitle is null || _partCaption is null || _partPicker is null)
        {
            return;
        }
        var part = MouseParts().FirstOrDefault(p => p.Binds == binds);
        if (part.Entry is null)
        {
            return;
        }
        Context.Memory.MousePart = part.Binds;
        _partBindings.Dispose();
        _partBindings = new SectionBindings();

        _partPickerUpdating = true;
        _partPicker.SelectedItem = _partPicker.Items.OfType<ComboBoxItem>().FirstOrDefault(i => (string?)i.Tag == part.Binds);
        _partPickerUpdating = false;
        var inGrid = HasSideGrid && ButtonNumber(part.Binds) >= FirstSideButton;
        Art.SelectedItemId = inGrid ? SideGridCallout : Art.Device?.Callouts.FirstOrDefault(c => c.Binds == part.Binds)?.Id;

        var spec = part.Entry.Spec;
        _partTitle.Text = part.Title;
        var saved = spec.Persistence == PropertyPersistence.Device ? "Saved on the mouse, so it works on any PC." : null;
        if (spec.Type == PropertyType.Enum && spec.Options.Count > 0)
        {
            _partCaption.Text = string.Join(" ", new[] { "What it does when you press it.", saved }.Where(s => s is not null));
            var tiles = ActionTiles(part.Entry, part.Title);
            if (inGrid)
            {
                var both = new StackPanel { Spacing = 14 };
                both.Children.Add(SideKeypad(part.Binds));
                both.Children.Add(tiles);
                _partBody.Content = both;
            }
            else
            {
                _partBody.Content = tiles;
            }
        }
        else
        {
            _partCaption.Text = string.Join(" ", new[] { "How far the pointer moves when you move the mouse.", saved }.Where(s => s is not null));
            var row = PropertySections.Row(part.Entry, Kind, _partBindings);
            row.Background = new SolidColorBrush(Microsoft.UI.Colors.Transparent);
            row.Padding = new Thickness(0);
            _partBody.Content = row;
        }
    }

    /// <summary>A button's actions as tiles: the one in use is checked; choosing another one sends it.</summary>
    private Grid ActionTiles(PropertyEntry entry, string title)
    {
        var options = entry.Spec.Options;
        var grid = new Grid { ColumnSpacing = 8, RowSpacing = 8 };
        AutomationProperties.SetName(grid, $"What the {title.ToLowerInvariant()} does");
        var tiles = new List<ToggleButton>();
        foreach (var o in options)
        {
            var name = new TextBlock { Text = o.Label, Style = UiFactory.S(Res.TextStyle.BodyStrong), TextTrimming = TextTrimming.CharacterEllipsis };
            var desc = new TextBlock { Text = ActionHint(o.Value), Style = UiFactory.S(Res.TextStyle.Caption), TextTrimming = TextTrimming.CharacterEllipsis, Opacity = 0.8 };
            var content = new StackPanel { Spacing = 1 };
            content.Children.Add(name);
            content.Children.Add(desc);
            var tile = new ToggleButton
            {
                Content = content,
                Tag = o.Value,
                HorizontalAlignment = HorizontalAlignment.Stretch,
                HorizontalContentAlignment = HorizontalAlignment.Left,
                Padding = new Thickness(12, 8, 12, 9),
                MinHeight = 54,
            };
            AutomationProperties.SetName(tile, o.Label);
            AutomationProperties.SetHelpText(tile, ActionHint(o.Value));
            tile.Click += (_, _) =>
            {
                if (entry.EnumValue == o.Value)
                {
                    tile.IsChecked = true; // choosing the action in use keeps it
                    return;
                }
                App.Properties.SetProperty(entry.DeviceId, entry.Id, o.Value);
                App.Shell.Announce($"{title}: {o.Label}");
            };
            tiles.Add(tile);
        }
        _partBindings.Track(entry, () =>
        {
            foreach (var t in tiles)
            {
                t.IsChecked = (string?)t.Tag == entry.EnumValue;
            }
        });
        UiFactory.LayTiles(grid, tiles, width => width >= 620 ? 4 : width >= 380 ? 3 : 2, 700);
        return grid;
    }

    /// <summary>
    /// The side grid as numbered keys laid out like the picture (4 along the side, 3 rows): choose one to change it.
    /// </summary>
    private StackPanel SideKeypad(string selectedBinds)
    {
        var side = MouseParts().Where(p => ButtonNumber(p.Binds) >= FirstSideButton).OrderBy(p => ButtonNumber(p.Binds)).ToList();
        const int columns = 4;
        var grid = new Grid { ColumnSpacing = 6, RowSpacing = 6, HorizontalAlignment = HorizontalAlignment.Left };
        for (var c = 0; c < columns; c++)
        {
            grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(44) });
        }
        for (var r = 0; r < (side.Count + columns - 1) / columns; r++)
        {
            grid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        }
        for (var i = 0; i < side.Count; i++)
        {
            var p = side[i];
            var key = new ToggleButton
            {
                Content = (i + 1).ToString(CultureInfo.CurrentCulture),
                IsChecked = p.Binds == selectedBinds,
                HorizontalAlignment = HorizontalAlignment.Stretch,
                Height = 36,
            };
            AutomationProperties.SetName(key, p.Title);
            AutomationProperties.SetHelpText(key, p.Entry.HasValue ? p.Entry.DisplayValue : "");
            ToolTipService.SetToolTip(key, $"{p.Title}: {(p.Entry.HasValue ? p.Entry.DisplayValue : "")}");
            var binds = p.Binds;
            key.Click += (_, _) => SelectPart(binds);
            Grid.SetColumn(key, i % columns);
            Grid.SetRow(key, i / columns);
            grid.Children.Add(key);
        }
        var label = UiFactory.Caption("Side buttons");
        label.Margin = new Thickness(0, 0, 0, 6);
        var panel = new StackPanel();
        panel.Children.Add(label);
        panel.Children.Add(grid);
        AutomationProperties.SetName(panel, "Side buttons");
        return panel;
    }

    private static string ActionHint(string value) => value switch
    {
        "click" => "The main click",
        "right_click" => "Opens menus",
        "middle_click" => "Like pressing the wheel",
        "back" => "Go back a page",
        "forward" => "Go forward a page",
        "dpi_cycle" => "Next pointer speed",
        "none" => "Does nothing",
        _ => "",
    };

    protected override void Dispose(bool disposing)
    {
        if (disposing)
        {
            _partBindings.Dispose();
            _side?.Dispose();
        }
        base.Dispose(disposing);
    }
}
