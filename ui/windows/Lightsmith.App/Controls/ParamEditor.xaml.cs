// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using System.Globalization;
using System.Text.Json;
using Lightsmith.Client;
using Microsoft.UI;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Media;
using Windows.UI;

namespace Lightsmith.App.Controls;

/// <summary>
/// Reusable editor generated from a list of <see cref="ParamSpec"/> (task 4.3): supports
/// <c>bool</c>, <c>number</c>, <c>enum</c>, <c>color</c>, and <c>color_list</c>.
/// </summary>
public sealed partial class ParamEditor : UserControl
{
    private static readonly string[] DefaultPalette =
        ["#ff0000", "#00ff00", "#0000ff", "#ff8800", "#00ffff", "#ff00ff", "#ffff00", "#ffffff"];

    private readonly List<(string Key, Func<object?> Getter)> _getters = [];
    private bool _suppressEvents;

    public ParamEditor() => InitializeComponent();

    /// <summary>Raised whenever the user modifies any parameter value.</summary>
    public event EventHandler? ValuesChanged;

    /// <summary>
    /// Rebuild editor controls for <paramref name="specs"/>. Initial values come from
    /// <paramref name="currentValues"/> when present and valid, otherwise from <see cref="ParamSpec.Default"/>.
    /// </summary>
    public void SetSpecs(IReadOnlyList<ParamSpec> specs, IReadOnlyDictionary<string, JsonElement>? currentValues = null)
    {
        _suppressEvents = true;
        try
        {
            RootPanel.Children.Clear();
            _getters.Clear();

            if (specs.Count == 0)
            {
                RootPanel.Children.Add(new TextBlock
                {
                    Text = "This effect has no configurable parameters.",
                    Style = TryStyle("SecondaryTextStyle"),
                });
                return;
            }

            foreach (var spec in specs)
            {
                var initial = currentValues is not null && currentValues.TryGetValue(spec.Key, out var cur)
                    ? cur
                    : spec.Default;
                var row = BuildRow(spec, initial, out var getter);
                _getters.Add((spec.Key, getter));
                RootPanel.Children.Add(row);
            }
        }
        finally
        {
            _suppressEvents = false;
        }
    }

    /// <summary>
    /// Collect current parameter values in the form accepted by <see cref="LightsmithClient.SetEffectAsync"/>:
    /// <c>bool</c>, <c>double</c>, <c>"#rrggbb"</c>, <c>string[]</c>, or enum <c>string</c>.
    /// </summary>
    public IReadOnlyDictionary<string, object?> GetValues()
    {
        var result = new Dictionary<string, object?>(_getters.Count, StringComparer.Ordinal);
        foreach (var (key, getter) in _getters)
        {
            result[key] = getter();
        }
        return result;
    }

    private UIElement BuildRow(ParamSpec spec, JsonElement initial, out Func<object?> getter)
    {
        var container = new StackPanel { Spacing = 6 };
        if (!string.IsNullOrWhiteSpace(spec.Description))
        {
            ToolTipService.SetToolTip(container, spec.Description);
        }

        switch (spec.Type)
        {
            case ParamTypes.Bool:
                BuildBool(container, spec, initial, out getter);
                break;
            case ParamTypes.Number:
                BuildNumber(container, spec, initial, out getter);
                break;
            case ParamTypes.Enum:
                BuildEnum(container, spec, initial, out getter);
                break;
            case ParamTypes.Color:
                BuildColor(container, spec, initial, out getter);
                break;
            case ParamTypes.ColorList:
                BuildColorList(container, spec, initial, out getter);
                break;
            default:
                AddHeader(container, spec);
                var raw = initial.ValueKind != JsonValueKind.Undefined ? initial.Clone() : spec.Default.Clone();
                container.Children.Add(new TextBlock
                {
                    Text = raw.ValueKind != JsonValueKind.Undefined ? raw.GetRawText() : "(unsupported parameter)",
                    Style = TryStyle("SecondaryTextStyle"),
                });
                getter = () => raw.ValueKind != JsonValueKind.Undefined ? raw : null;
                break;
        }

        NameControls(container, string.IsNullOrWhiteSpace(spec.Label) ? spec.Key : spec.Label);
        return container;
    }

    /// <summary>
    /// Give every interactive control in a parameter row the parameter's label as its automation name, so screen
    /// readers say "Period, slider" instead of an unnamed slider. Controls that already have a name keep it.
    /// </summary>
    private static void NameControls(DependencyObject root, string label)
    {
        if (root is Panel panel)
        {
            foreach (var child in panel.Children)
            {
                NameControls(child, label);
            }
            return;
        }
        if (root is Control control && string.IsNullOrEmpty(Microsoft.UI.Xaml.Automation.AutomationProperties.GetName(control)))
        {
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(control, label);
        }
    }

    private void BuildBool(StackPanel container, ParamSpec spec, JsonElement initial, out Func<object?> getter)
    {
        AddHeader(container, spec);
        var value = initial.ValueKind switch
        {
            JsonValueKind.True => true,
            JsonValueKind.False => false,
            _ => spec.Default.ValueKind == JsonValueKind.True,
        };
        var toggle = new ToggleSwitch
        {
            IsOn = value,
            OnContent = "On",
            OffContent = "Off",
            MinWidth = 0,
        };
        toggle.Toggled += (_, _) => RaiseValuesChanged();
        container.Children.Add(toggle);
        getter = () => toggle.IsOn;
    }

    private void BuildNumber(StackPanel container, ParamSpec spec, JsonElement initial, out Func<object?> getter)
    {
        var fallback = TryGetDouble(spec.Default, out var defVal) ? defVal : spec.Min ?? 0.0;
        var current = TryGetDouble(initial, out var curVal) ? curVal : fallback;

        if (spec.Min is double min && spec.Max is double max && max > min)
        {
            var step = spec.Step is double s && s > 0 ? s : ComputeDefaultStep(min, max);
            current = Math.Clamp(current, min, max);

            var valueLabel = new TextBlock
            {
                Text = FormatNumber(current, step, spec.Unit),
                Style = TryStyle("SecondaryTextStyle"),
                VerticalAlignment = VerticalAlignment.Center,
            };
            AddHeader(container, spec, valueLabel);

            var slider = new Slider
            {
                Minimum = min,
                Maximum = max,
                StepFrequency = step,
                SmallChange = step,
                SnapsTo = SliderSnapsTo.StepValues,
                Value = current,
                IsThumbToolTipEnabled = false,
                HorizontalAlignment = HorizontalAlignment.Stretch,
            };
            slider.ValueChanged += (_, args) =>
            {
                var rounded = RoundToStep(args.NewValue, step);
                valueLabel.Text = FormatNumber(rounded, step, spec.Unit);
                RaiseValuesChanged();
            };
            container.Children.Add(slider);
            getter = () => RoundToStep(slider.Value, step);
        }
        else
        {
            AddHeader(container, spec);
            var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
            var box = new NumberBox
            {
                Value = current,
                SpinButtonPlacementMode = NumberBoxSpinButtonPlacementMode.Inline,
                SmallChange = spec.Step is double st && st > 0 ? st : 1.0,
                Minimum = spec.Min ?? double.MinValue,
                Maximum = spec.Max ?? double.MaxValue,
                MinWidth = 140,
            };
            box.ValueChanged += (_, _) => RaiseValuesChanged();
            row.Children.Add(box);
            if (!string.IsNullOrWhiteSpace(spec.Unit))
            {
                row.Children.Add(new TextBlock
                {
                    Text = spec.Unit,
                    Style = TryStyle("SecondaryTextStyle"),
                    VerticalAlignment = VerticalAlignment.Center,
                });
            }
            container.Children.Add(row);
            getter = () => double.IsNaN(box.Value) ? fallback : box.Value;
        }
    }

    private void BuildEnum(StackPanel container, ParamSpec spec, JsonElement initial, out Func<object?> getter)
    {
        AddHeader(container, spec);
        var options = spec.Options ?? [];
        var items = options.Select(o => new EnumOption(o, FormatOptionLabel(o))).ToList();

        var initialStr = initial.ValueKind == JsonValueKind.String
            ? initial.GetString()
            : spec.Default.ValueKind == JsonValueKind.String
                ? spec.Default.GetString()
                : null;

        var combo = new ComboBox
        {
            ItemsSource = items,
            MinWidth = 200,
            HorizontalAlignment = HorizontalAlignment.Left,
        };
        if (items.Count > 0)
        {
            var idx = initialStr is not null
                ? items.FindIndex(i => string.Equals(i.Value, initialStr, StringComparison.OrdinalIgnoreCase))
                : -1;
            combo.SelectedIndex = idx >= 0 ? idx : 0;
        }
        combo.SelectionChanged += (_, _) => RaiseValuesChanged();
        container.Children.Add(combo);
        getter = () => (combo.SelectedItem as EnumOption)?.Value ?? (options.Count > 0 ? options[0] : "");
    }

    private void BuildColor(StackPanel container, ParamSpec spec, JsonElement initial, out Func<object?> getter)
    {
        AddHeader(container, spec);
        var hex = ExtractHex(initial) ?? ExtractHex(spec.Default) ?? "#ffffff";
        var hexLabel = new TextBlock
        {
            Text = hex,
            Style = TryStyle("SecondaryTextStyle"),
            FontFamily = new FontFamily("Consolas"),
            VerticalAlignment = VerticalAlignment.Center,
        };

        var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 10 };
        var button = CreateColorSwatchButton(hex, newHex =>
        {
            hex = newHex;
            hexLabel.Text = newHex;
            RaiseValuesChanged();
        });
        row.Children.Add(button);
        row.Children.Add(hexLabel);
        container.Children.Add(row);
        getter = () => hex;
    }

    private void BuildColorList(StackPanel container, ParamSpec spec, JsonElement initial, out Func<object?> getter)
    {
        var minLen = Math.Max(0, spec.MinLen ?? 1);
        var maxLen = Math.Max(minLen, spec.MaxLen ?? 8);

        var initialList = ExtractHexList(initial) ?? ExtractHexList(spec.Default) ?? [];
        var colors = new List<string>(initialList);
        while (colors.Count < minLen)
        {
            colors.Add(DefaultPalette[colors.Count % DefaultPalette.Length]);
        }
        if (colors.Count > maxLen)
        {
            colors.RemoveRange(maxLen, colors.Count - maxLen);
        }

        var countLabel = new TextBlock
        {
            Style = TryStyle("SecondaryTextStyle"),
            VerticalAlignment = VerticalAlignment.Center,
        };
        AddHeader(container, spec, countLabel);

        var editor = BuildColorListEditor(colors, minLen, maxLen, () =>
        {
            countLabel.Text = minLen == maxLen ? $"{colors.Count}" : $"{colors.Count} ({minLen}–{maxLen})";
            RaiseValuesChanged();
        });
        countLabel.Text = minLen == maxLen ? $"{colors.Count}" : $"{colors.Count} ({minLen}–{maxLen})";
        container.Children.Add(editor);
        getter = () => colors.ToArray();
    }

    /// <summary>
    /// Build an interactive colour-swatch list with add/remove controls respecting <paramref name="minLen"/> and
    /// <paramref name="maxLen"/>. Shared with hardware mode parameter editing on <c>DeviceDetailPage</c>.
    /// </summary>
    public static UIElement BuildColorListEditor(List<string> colors, int minLen, int maxLen, Action onChanged)
    {
        var swatchesPanel = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        var addButton = new Button
        {
            Content = new FontIcon { Glyph = "\uE710", FontSize = 12 },
            Width = 32,
            Height = 32,
            Padding = new Thickness(0),
            CornerRadius = new CornerRadius(16),
        };
        ToolTipService.SetToolTip(addButton, "Add colour");

        var removeButton = new Button
        {
            Content = new FontIcon { Glyph = "\uE738", FontSize = 12 },
            Width = 32,
            Height = 32,
            Padding = new Thickness(0),
            CornerRadius = new CornerRadius(16),
        };
        ToolTipService.SetToolTip(removeButton, "Remove last colour");

        void Rebuild()
        {
            swatchesPanel.Children.Clear();
            var canRemove = colors.Count > minLen;
            for (var i = 0; i < colors.Count; i++)
            {
                var idx = i;
                var btn = CreateColorSwatchButton(
                    colors[idx],
                    newHex =>
                    {
                        colors[idx] = newHex;
                        onChanged();
                    },
                    onRemove: canRemove
                        ? () =>
                        {
                            if (colors.Count > minLen && idx < colors.Count)
                            {
                                colors.RemoveAt(idx);
                                Rebuild();
                                onChanged();
                            }
                        }
                        : null);
                swatchesPanel.Children.Add(btn);
            }

            addButton.IsEnabled = colors.Count < maxLen;
            removeButton.IsEnabled = colors.Count > minLen;
            addButton.Visibility = minLen == maxLen ? Visibility.Collapsed : Visibility.Visible;
            removeButton.Visibility = minLen == maxLen ? Visibility.Collapsed : Visibility.Visible;
        }

        addButton.Click += (_, _) =>
        {
            if (colors.Count >= maxLen)
            {
                return;
            }
            colors.Add(DefaultPalette[colors.Count % DefaultPalette.Length]);
            Rebuild();
            onChanged();
        };

        removeButton.Click += (_, _) =>
        {
            if (colors.Count <= minLen || colors.Count == 0)
            {
                return;
            }
            colors.RemoveAt(colors.Count - 1);
            Rebuild();
            onChanged();
        };

        Rebuild();

        var outer = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        outer.Children.Add(swatchesPanel);
        outer.Children.Add(addButton);
        outer.Children.Add(removeButton);

        return new ScrollViewer
        {
            Content = outer,
            HorizontalScrollBarVisibility = ScrollBarVisibility.Auto,
            HorizontalScrollMode = ScrollMode.Auto,
            VerticalScrollBarVisibility = ScrollBarVisibility.Disabled,
            VerticalScrollMode = ScrollMode.Disabled,
        };
    }

    /// <summary>
    /// Create a circular swatch button that opens a <see cref="Flyout"/> with a no-alpha <see cref="ColorPicker"/>.
    /// </summary>
    public static Button CreateColorSwatchButton(string initialHex, Action<string> onColorChanged, Action? onRemove = null)
    {
        var currentColor = ParseColor(initialHex);
        var brush = new SolidColorBrush(currentColor);
        var swatch = new Border
        {
            Style = TryStyle("SwatchStyle"),
            Background = brush,
        };

        var button = new Button
        {
            Content = swatch,
            Padding = new Thickness(0),
            Background = new SolidColorBrush(Colors.Transparent),
            BorderThickness = new Thickness(0),
            CornerRadius = new CornerRadius(16),
            MinWidth = 32,
            MinHeight = 32,
        };
        ToolTipService.SetToolTip(button, ColorUtil.ToHex(currentColor.R, currentColor.G, currentColor.B));

        var picker = new ColorPicker
        {
            Color = currentColor,
            IsAlphaEnabled = false,
            IsAlphaSliderVisible = false,
            IsAlphaTextInputVisible = false,
            IsColorSliderVisible = true,
            IsColorChannelTextInputVisible = true,
            IsHexInputVisible = true,
            IsColorPreviewVisible = true,
            IsMoreButtonVisible = false,
        };

        var syncing = false;
        picker.ColorChanged += (_, args) =>
        {
            if (syncing)
            {
                return;
            }
            var c = args.NewColor;
            currentColor = Color.FromArgb(255, c.R, c.G, c.B);
            brush.Color = currentColor;
            var hex = ColorUtil.ToHex(currentColor.R, currentColor.G, currentColor.B);
            ToolTipService.SetToolTip(button, hex);
            onColorChanged(hex);
        };

        var flyoutContent = new StackPanel { Spacing = 8 };
        flyoutContent.Children.Add(picker);

        var flyout = new Flyout { Content = flyoutContent };
        if (onRemove is not null)
        {
            var removeBtn = new Button
            {
                Content = "Remove colour",
                HorizontalAlignment = HorizontalAlignment.Stretch,
            };
            removeBtn.Click += (_, _) =>
            {
                flyout.Hide();
                onRemove();
            };
            flyoutContent.Children.Add(removeBtn);
        }

        flyout.Opening += (_, _) =>
        {
            syncing = true;
            try
            {
                picker.Color = currentColor;
            }
            finally
            {
                syncing = false;
            }
        };

        button.Flyout = flyout;
        return button;
    }

    private static void AddHeader(StackPanel container, ParamSpec spec, FrameworkElement? trailing = null)
    {
        var label = new TextBlock
        {
            Text = string.IsNullOrWhiteSpace(spec.Label) ? spec.Key : spec.Label,
            Style = TryStyle("BodyStrongTextBlockStyle"),
            VerticalAlignment = VerticalAlignment.Center,
        };

        if (trailing is null)
        {
            container.Children.Add(label);
        }
        else
        {
            var header = new Grid();
            header.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            header.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            Grid.SetColumn(label, 0);
            Grid.SetColumn(trailing, 1);
            header.Children.Add(label);
            header.Children.Add(trailing);
            container.Children.Add(header);
        }

        if (!string.IsNullOrWhiteSpace(spec.Description))
        {
            container.Children.Add(new TextBlock
            {
                Text = spec.Description,
                Style = TryStyle("SecondaryTextStyle"),
            });
        }
    }

    private void RaiseValuesChanged()
    {
        if (!_suppressEvents)
        {
            ValuesChanged?.Invoke(this, EventArgs.Empty);
        }
    }

    private static Style? TryStyle(string key) =>
        Application.Current.Resources.TryGetValue(key, out var v) ? v as Style : null;

    private static bool TryGetDouble(JsonElement el, out double value)
    {
        if (el.ValueKind == JsonValueKind.Number && el.TryGetDouble(out value))
        {
            return true;
        }
        value = 0;
        return false;
    }

    private static string? ExtractHex(JsonElement el)
    {
        if (el.ValueKind == JsonValueKind.String
            && ColorUtil.TryParseHex(el.GetString(), out var r, out var g, out var b))
        {
            return ColorUtil.ToHex(r, g, b);
        }
        return null;
    }

    private static List<string>? ExtractHexList(JsonElement el)
    {
        if (el.ValueKind != JsonValueKind.Array)
        {
            return null;
        }
        var list = new List<string>();
        foreach (var item in el.EnumerateArray())
        {
            if (ExtractHex(item) is { } hex)
            {
                list.Add(hex);
            }
        }
        return list.Count > 0 ? list : null;
    }

    private static Color ParseColor(string? hex) =>
        ColorUtil.TryParseHex(hex, out var r, out var g, out var b)
            ? Color.FromArgb(255, r, g, b)
            : Colors.White;

    private static double ComputeDefaultStep(double min, double max)
    {
        var span = max - min;
        if (span <= 2) return 0.05;
        if (span <= 20) return 0.1;
        return 1.0;
    }

    private static double RoundToStep(double value, double step)
    {
        if (step <= 0)
        {
            return value;
        }
        var decimals = Math.Clamp((int)Math.Ceiling(-Math.Log10(step)), 0, 6);
        return Math.Round(value, decimals, MidpointRounding.AwayFromZero);
    }

    private static string FormatNumber(double value, double step, string? unit)
    {
        var rounded = RoundToStep(value, step);
        var formatted = rounded.ToString("0.###", CultureInfo.InvariantCulture);
        return string.IsNullOrWhiteSpace(unit) ? formatted : $"{formatted} {unit}";
    }

    /// <summary>Format snake_case option values (e.g. <c>counter_clockwise</c> → <c>Counter clockwise</c>).</summary>
    public static string FormatOptionLabel(string raw)
    {
        if (string.IsNullOrWhiteSpace(raw))
        {
            return raw;
        }
        var text = raw.Replace('_', ' ').Replace('-', ' ');
        return char.ToUpperInvariant(text[0]) + text[1..];
    }

    private sealed record EnumOption(string Value, string Label)
    {
        public override string ToString() => Label;
    }
}
