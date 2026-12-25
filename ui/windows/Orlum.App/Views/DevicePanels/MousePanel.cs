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

namespace Orlum.App.Views.DevicePanels;

/// <summary>
/// The Mouse page, after Windows Settings › Bluetooth &amp; devices › Mouse, led by the mouse itself: its picture beside
/// one row per button ("Left button", "Wheel button", ...) with a drop-down each. Pointing at a row lights its button
/// on the picture, and pointing at a button on the picture marks its row. A mouse with many buttons keeps the side
/// grid under "Side buttons". Then Pointer (pointer speed with the DPI steps, polling rate, the wheel), how the
/// buttons click, Lighting when it has lights, and Power. Battery and connection are in the header and not repeated. A mouse without buttons to change
/// (only a battery and a polling rate) gets the picture on its own and its pointer rows.
/// </summary>
internal sealed class MousePanel : DevicePanel
{
    /// <summary>Width of every drop-down and slider on the page, so they line up.</summary>
    private const double ControlWidth = 200;

    /// <summary>Narrower than this, the picture goes above the button rows.</summary>
    private const double SideBySideWidth = 720;

    /// <summary>The picture beside the rows grows with them up to this height.</summary>
    private const double MaxPictureHeight = 372;

    private readonly Dictionary<int, SettingsRow> _buttonRows = [];
    private readonly Dictionary<int, PropertyEntry> _buttons = [];
    private MousePicture? _picture;
    private SettingsExpanderRow? _side;
    private IReadOnlyList<int> _sideNumbers = [];
    private int? _hoveredRow;
    private int? _focusedRow;
    private int? _hoveredDot;

    public MousePanel(DevicePanelContext context)
        : base(context)
    {
    }

    /// <summary>The page's large picture with labels is not used: this page draws its own calm one.</summary>
    public override bool ShowsPicture => false;

    public override bool ShowsHeaderPicture => false;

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

    private int MouseButtonCount() =>
        !App.Capabilities.HasProperties ? 0 : App.Properties.GetSpecs(Device.Id).Count(p => PropertyIds.IsButtonAction(p.Id));

    protected override bool Build(DevicePagePlan plan)
    {
        var entries = plan.Sections
            .SelectMany(s => s.Properties)
            .Select(p => App.Properties.GetEntry(Device.Id, p.Id))
            .OfType<PropertyEntry>()
            .DistinctBy(e => e.Id)
            .ToList();
        var handled = new HashSet<string>(StringComparer.Ordinal);
        PropertyEntry? Take(string id)
        {
            var e = entries.FirstOrDefault(x => x.Id == id);
            if (e is not null)
            {
                handled.Add(id);
            }
            return e;
        }

        // The rows of everything in a group that has no row of its own.
        List<FrameworkElement> TakeGroup(PropertyGroup group)
        {
            var rest = entries.Where(e => e.Spec.Group == group && !handled.Contains(e.Id)).ToList();
            handled.UnionWith(rest.Select(e => e.Id));
            return rest.Select(e => (FrameworkElement)PropertySections.Row(e, Kind, Context.Bindings)).ToList();
        }

        foreach (var e in entries.Where(e => PropertyIds.IsButtonAction(e.Id)))
        {
            _buttons[MouseWording.ButtonNumber(e.Id)] = e;
            handled.Add(e.Id);
        }
        var dpi = Take(PropertyIds.PointerDpi);
        var polling = Take(PropertyIds.PointerPollingRateHz);
        var sleep = Take(PropertyIds.PowerAutoOffMinutes);
        // The header shows the battery and how the mouse is connected.
        handled.UnionWith(entries.Where(e => e.Spec.Group is PropertyGroup.Battery or PropertyGroup.Connection).Select(e => e.Id));
        var hasBattery = entries.Any(e => e.Id == PropertyIds.BatteryLevel);

        BuildLead();

        var pointer = new List<FrameworkElement>();
        if (dpi is not null)
        {
            pointer.Add(PointerSpeedRow(dpi));
        }
        if (polling is not null)
        {
            pointer.Add(PollingRateRow(polling, hasBattery));
        }
        // Who sets the speed comes first: the rows under it depend on it.
        if (Take(PropertyIds.PointerSettingsSource) is { } source)
        {
            pointer.Insert(0, PropertySections.Row(source, Kind, Context.Bindings));
        }
        pointer.AddRange(TakeGroup(PropertyGroup.Pointer));
        AddGroup("pointer", "Pointer", pointer);
        // How the buttons click, on mice that let you set it. What they do is beside the picture.
        AddGroup(_buttons.Count == 0 ? "buttons" : "button-feel", "Button feel", TakeGroup(PropertyGroup.Buttons));

        if (plan.Sections.Any(s => s.Kind == DeviceSectionKind.Lighting))
        {
            Context.AddLighting();
        }

        var power = TakeGroup(PropertyGroup.Power);
        if (sleep is not null)
        {
            power.Insert(0, SleepRow(sleep));
        }
        AddGroup("power", "Power", power);

        foreach (var section in plan.Sections)
        {
            var rest = section with { Properties = section.Properties.Where(p => !handled.Contains(p.Id)).ToList() };
            foreach (var built in PropertySections.Build(rest, Device.Id, Kind, Context.Bindings))
            {
                Context.AddTo(Context.Sections, built);
            }
        }
        return true;
    }

    // ------------------------------------------------------------------ the mouse and its buttons

    /// <summary>The picture, and beside it (or under it on narrow windows) a row per button.</summary>
    private void BuildLead()
    {
        var (open, side) = MouseWording.SplitButtons(_buttons.Keys);
        _sideNumbers = side;
        _picture = new MousePicture(Art.Device, _buttons.Keys.ToList(), side, _buttons.Count > 0 ? 260 : 180, card: _buttons.Count > 0);
        _picture.Hovered += OnDotHovered;
        _picture.Invoked += OnDotInvoked;

        if (_buttons.Count == 0)
        {
            // Only the mouse to show: the mouse itself opens the page, on the page and not in a box.
            _picture.Element.Margin = new Thickness(0, 8, 0, 0);
            _picture.Element.Height = 212;
            Context.Sections.Children.Add(_picture.Element);
            return;
        }

        var group = new SettingsGroup { VerticalAlignment = VerticalAlignment.Top };
        AutomationProperties.SetName(group, "Buttons");
        foreach (var n in open)
        {
            group.Items.Add(ButtonRow(n));
        }
        if (side.Count > 0)
        {
            group.Items.Add(SideButtons(side));
        }

        var layout = new Grid { ColumnSpacing = 4, RowSpacing = 4 };
        layout.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(5, GridUnitType.Star) });
        layout.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(7, GridUnitType.Star) });
        layout.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        layout.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        layout.Children.Add(_picture.Element);
        layout.Children.Add(group);
        void Arrange(double width)
        {
            var wide = width >= SideBySideWidth;
            layout.ColumnDefinitions[0].Width = new GridLength(wide ? 5 : 1, GridUnitType.Star);
            layout.ColumnDefinitions[1].Width = wide ? new GridLength(7, GridUnitType.Star) : new GridLength(0);
            layout.ColumnSpacing = wide ? 4 : 0;
            Grid.SetColumn(group, wide ? 1 : 0);
            Grid.SetRow(group, wide ? 0 : 1);
            FitPicture(wide);
        }
        // Beside the rows the picture is as tall as they are, up to a calm height (open side buttons make the rows
        // much taller); above them it keeps that calm height.
        void FitPicture(bool wide) =>
            _picture.Element.Height = wide ? Math.Clamp(group.ActualHeight, 220, MaxPictureHeight) : 220;
        group.SizeChanged += (_, _) => FitPicture(layout.ActualWidth >= SideBySideWidth);
        _picture.Element.VerticalAlignment = VerticalAlignment.Top;
        layout.SizeChanged += (_, e) =>
        {
            if ((e.NewSize.Width >= SideBySideWidth) != (e.PreviousSize.Width >= SideBySideWidth) || e.PreviousSize.Width == 0)
            {
                Arrange(e.NewSize.Width);
            }
        };
        Arrange(1000);

        var saved = _buttons.Values.Any(b => b.Spec.IsWritable && b.Spec.Persistence == PropertyPersistence.Device);
        var panel = new StackPanel();
        panel.Children.Add(new SectionHeader { Title = "Buttons", Caption = saved ? "Saved on the mouse, so they work on any PC." : null });
        panel.Children.Add(layout);
        Context.Sections.Children.Add(panel);
        Context.Register("buttons", "Buttons", panel);
    }

    /// <summary>"Left button" with what it does in a drop-down.</summary>
    private SettingsRow ButtonRow(int n)
    {
        var entry = _buttons[n];
        var row = new SettingsRow { Header = ButtonTitle(n), Tag = entry.Id };
        row.Content = ActionPicker(entry, row);
        _buttonRows[n] = row;
        row.PointerEntered += (_, _) => SetHoveredRow(n);
        row.PointerExited += (_, _) => SetHoveredRow(null);
        return row;
    }

    private string ButtonTitle(int n) => PropertySections.Describe(_buttons[n].Spec, Kind).Title;

    /// <summary>The side grid of a mouse with many buttons, folded away: the card says how many are in use.</summary>
    private SettingsExpanderRow SideButtons(IReadOnlyList<int> numbers)
    {
        _side = new SettingsExpanderRow { Header = "Side buttons" };
        var rows = numbers.Select(n => (object)ButtonRow(n)).ToList();
        _side.Items = rows;
        void Summarise() => _side.Description = MouseWording.SideSummary(numbers.Select(n => _buttons[n].EnumValue).ToList());
        foreach (var n in numbers)
        {
            Context.Bindings.Track(_buttons[n], Summarise);
        }
        var first = numbers[0];
        _side.PointerEntered += (_, _) => SetHoveredRow(first);
        _side.PointerExited += (_, _) => SetHoveredRow(null);
        return _side;
    }

    /// <summary>A button's actions in a drop-down; a button that can't be changed shows its action as text.</summary>
    private FrameworkElement ActionPicker(PropertyEntry entry, SettingsRow row)
    {
        var options = entry.Spec.Options;
        var n = MouseWording.ButtonNumber(entry.Id);
        if (!entry.Spec.IsWritable || options.Count == 0)
        {
            var text = new TextBlock { Style = UiFactory.S(Res.TextStyle.Body), VerticalAlignment = VerticalAlignment.Center };
            Context.Bindings.Track(entry, () => text.Text = entry.HasValue ? entry.DisplayValue : "");
            return text;
        }
        var combo = new ComboBox { Width = ControlWidth };
        foreach (var o in options)
        {
            combo.Items.Add(o.Label);
        }
        var updating = false;
        Context.Bindings.Track(entry, () =>
        {
            updating = true;
            combo.SelectedIndex = options.ToList().FindIndex(o => o.Value == entry.EnumValue);
            updating = false;
        });
        combo.SelectionChanged += (_, _) =>
        {
            if (updating || combo.SelectedIndex < 0 || options[combo.SelectedIndex].Value == entry.EnumValue)
            {
                return;
            }
            row.Description = null!;
            App.Properties.SetProperty(entry.DeviceId, entry.Id, options[combo.SelectedIndex].Value);
        };
        combo.GotFocus += (_, _) => SetFocusedRow(n);
        combo.LostFocus += (_, _) => SetFocusedRow(null);
        return combo;
    }

    // ------------------------------------------------------------------ picture and rows point at each other

    private void SetHoveredRow(int? n)
    {
        _hoveredRow = n;
        UpdatePicture();
    }

    private void SetFocusedRow(int? n)
    {
        _focusedRow = n;
        UpdatePicture();
    }

    private void UpdatePicture() => _picture?.Highlight(_hoveredDot ?? _hoveredRow ?? _focusedRow);

    /// <summary>A button on the picture is pointed at: its row (or the side buttons' card) gets an accent outline.</summary>
    private void OnDotHovered(int? n)
    {
        _hoveredDot = n;
        UpdatePicture();
        foreach (var (number, row) in _buttonRows)
        {
            Mark(row, n == number);
        }
        if (_side is not null)
        {
            Mark(_side, n is { } s && _sideNumbers.Contains(s));
        }
    }

    private static void Mark(Control card, bool on)
    {
        if (on)
        {
            card.BorderBrush = ThemeBrushes.Resolve(card, Res.Brush.Accent);
        }
        else
        {
            card.ClearValue(Control.BorderBrushProperty);
        }
    }

    /// <summary>A button on the picture is clicked: go to its drop-down (opening the side buttons when needed).</summary>
    private void OnDotInvoked(int n)
    {
        if (_side is not null && _sideNumbers.Contains(n))
        {
            _side.IsExpanded = true;
            _side.StartBringIntoView(new BringIntoViewOptions { AnimationDesired = PreviewTimer.AnimationsEnabled });
            return;
        }
        if (_buttonRows.TryGetValue(n, out var row) && row.Content is Control c)
        {
            c.Focus(FocusState.Keyboard);
        }
    }

    // ------------------------------------------------------------------ a change that went back

    /// <summary>
    /// The mouse refused a button change because it would leave no button to click: the drop-down is back on Click
    /// already (the store restores the value), so the row says why, in place of the page's general message.
    /// </summary>
    public override bool ExplainRejection(PropertyRejection rejection)
    {
        var n = MouseWording.ButtonNumber(rejection.PropertyId);
        if (n == 0 || !_buttonRows.TryGetValue(n, out var row))
        {
            return false;
        }
        var actions = _buttons.ToDictionary(b => b.Key, b => b.Value.EnumValue);
        if (!MouseWording.IsOnlyClick(n, actions))
        {
            return false;
        }
        if (_side is not null && _sideNumbers.Contains(n))
        {
            _side.IsExpanded = true;
        }
        row.Description = MouseWording.OnlyClickReason;
        App.Shell.Announce($"{ButtonTitle(n)} stays Click. {MouseWording.OnlyClickReason}");
        return true;
    }

    // ------------------------------------------------------------------ pointer and power

    /// <summary>Pointer speed: the DPI at the left of a slider with a step for each setting the mouse has.</summary>
    private SettingsRow PointerSpeedRow(PropertyEntry entry)
    {
        var spec = entry.Spec;
        var (title, glyph, _) = PropertySections.Describe(spec, Kind);
        var row = new SettingsRow { Header = title, Glyph = glyph, Description = MouseWording.PointerSpeedDescription, Tag = entry.Id };
        if (!spec.IsWritable || spec.Min is not { } min || spec.Max is not { } max || max <= min)
        {
            var text = new TextBlock { Style = UiFactory.S(Res.TextStyle.Body), VerticalAlignment = VerticalAlignment.Center };
            Context.Bindings.Track(entry, () => text.Text = entry.NumberValue is { } v ? MouseWording.Dpi(v) : "");
            row.Content = text;
            return row;
        }
        var step = spec.Step is > 0 ? spec.Step.Value : 1;
        var steps = (max - min) / step;
        var (content, slider, value) = UiFactory.ValueSlider(title, min, max, step);
        // A tick for each setting the mouse has, when they are few enough to tell apart.
        slider.TickFrequency = steps <= 24 ? step : 0;
        slider.TickPlacement = steps <= 24 ? TickPlacement.Outside : TickPlacement.None;
        slider.LargeChange = step * Math.Max(1, Math.Round(steps / 8));
        value.MinWidth = 72;
        var updating = false;
        Context.Bindings.Track(entry, () =>
        {
            updating = true;
            if (entry.NumberValue is { } v)
            {
                slider.Value = v;
            }
            updating = false;
            value.Text = entry.NumberValue is { } shown ? MouseWording.Dpi(shown) : "";
        });
        slider.ValueChanged += (_, e) =>
        {
            value.Text = MouseWording.Dpi(e.NewValue);
            if (!updating)
            {
                App.Properties.SetProperty(entry.DeviceId, entry.Id, e.NewValue);
            }
        };
        row.Content = content;
        return row;
    }

    /// <summary>Polling rate: a drop-down of the rates the mouse offers, or the rate as text when it is fixed.</summary>
    private SettingsRow PollingRateRow(PropertyEntry entry, bool hasBattery)
    {
        var spec = entry.Spec;
        var canChange = spec.IsWritable && spec.Type == PropertyType.Enum && spec.Options.Count > 1;
        var row = new SettingsRow
        {
            Header = "Polling rate",
            Glyph = PropertySections.Describe(spec, Kind).Glyph,
            Description = MouseWording.PollingRateDescription(canChange, hasBattery),
            Tag = entry.Id,
        };
        if (!canChange)
        {
            var text = new TextBlock { Style = UiFactory.S(Res.TextStyle.Body), VerticalAlignment = VerticalAlignment.Center, IsTextSelectionEnabled = true };
            Context.Bindings.Track(entry, () =>
            {
                text.Text = entry.HasValue ? entry.DisplayValue : entry.Reading ?? "Not known yet";
                AutomationProperties.SetName(text, $"Polling rate: {text.Text}");
            });
            row.Content = text;
            return row;
        }
        var options = spec.Options;
        var combo = new ComboBox { Width = ControlWidth };
        foreach (var o in options)
        {
            combo.Items.Add(o.Label);
        }
        var updating = false;
        Context.Bindings.Track(entry, () =>
        {
            updating = true;
            combo.SelectedIndex = options.ToList().FindIndex(o => o.Value == entry.EnumValue);
            updating = false;
        });
        combo.SelectionChanged += (_, _) =>
        {
            if (updating || combo.SelectedIndex < 0)
            {
                return;
            }
            // Rates are numbers on the wire when the mouse reports them as numbers.
            var raw = options[combo.SelectedIndex].Value;
            object value = entry.Value is { ValueKind: System.Text.Json.JsonValueKind.Number }
                && double.TryParse(raw, NumberStyles.Float, CultureInfo.InvariantCulture, out var hz) ? hz : raw;
            App.Properties.SetProperty(entry.DeviceId, entry.Id, value);
        };
        row.Content = combo;
        return row;
    }

    /// <summary>"Go to sleep after" with round numbers of minutes, as Windows offers for the screen.</summary>
    private FrameworkElement SleepRow(PropertyEntry entry)
    {
        var spec = entry.Spec;
        var glyph = PropertySections.Describe(spec, Kind).Glyph;
        if (!spec.IsWritable || spec.Type != PropertyType.Number || spec.Min is not { } min || spec.Max is not { } max || max <= min)
        {
            return PropertySections.Row(entry, Kind, Context.Bindings, titleOverride: "Go to sleep after");
        }
        var row = new SettingsRow
        {
            Header = "Go to sleep after",
            Description = "When the mouse isn't moved for this long",
            Glyph = glyph,
            Tag = entry.Id,
        };
        var combo = new ComboBox { Width = ControlWidth };
        List<double> choices = [];
        var updating = false;
        Context.Bindings.Track(entry, () =>
        {
            updating = true;
            choices = MouseWording.SleepChoices(min, max, spec.Step ?? 1, entry.NumberValue).ToList();
            combo.Items.Clear();
            foreach (var c in choices)
            {
                combo.Items.Add(MouseWording.Minutes(c));
            }
            combo.SelectedIndex = entry.NumberValue is { } v ? choices.FindIndex(c => Math.Abs(c - v) < 1e-6) : -1;
            updating = false;
        });
        combo.SelectionChanged += (_, _) =>
        {
            if (!updating && combo.SelectedIndex >= 0 && combo.SelectedIndex < choices.Count)
            {
                App.Properties.SetProperty(entry.DeviceId, entry.Id, choices[combo.SelectedIndex]);
            }
        };
        row.Content = combo;
        return row;
    }

    /// <summary>A heading and its cards, registered for search.</summary>
    private void AddGroup(string key, string title, IReadOnlyList<FrameworkElement> rows)
    {
        if (rows.Count == 0)
        {
            return;
        }
        var panel = new StackPanel();
        panel.Children.Add(new SectionHeader { Title = title });
        var group = new SettingsGroup();
        AutomationProperties.SetName(group, title);
        foreach (var r in rows)
        {
            group.Items.Add(r);
        }
        panel.Children.Add(group);
        Context.AddTo(Context.Sections, new BuiltSection(key, title, panel));
    }

    protected override void Dispose(bool disposing)
    {
        if (disposing)
        {
            _picture?.Dispose();
        }
        base.Dispose(disposing);
    }
}
