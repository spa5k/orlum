// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Windows.Foundation;
using Windows.System;

namespace Lightsmith.App.Controls;

/// <summary>
/// A quiet choice of one of a few options shown side by side (design sample <c>Segmented</c>). It is a
/// <see cref="ListBox"/> underneath, so UI Automation sees a <c>Selection</c> container whose segments are
/// <c>SelectionItem</c>s, and it is one tab stop: Left/Right (and Up/Down, Home/End) move the selection.
/// Set <c>AutomationProperties.Name</c> to what is being chosen ("Pointer speed"). Items are strings or any content;
/// use <see cref="Selector.SelectedIndex"/> / <see cref="Selector.SelectedItem"/> and <c>SelectionChanged</c>.
/// <see cref="IsStretched"/> makes the segments share the available width equally.
/// </summary>
public partial class SegmentedControl : ListBox
{
    public static readonly DependencyProperty IsStretchedProperty = DependencyProperty.Register(
        nameof(IsStretched), typeof(bool), typeof(SegmentedControl), new PropertyMetadata(false, OnStretchedChanged));

    public SegmentedControl()
    {
        SelectionMode = SelectionMode.Single;
        // One tab stop for the whole control; arrows move inside.
        TabNavigation = KeyboardNavigationMode.Once;
        HorizontalAlignment = HorizontalAlignment.Left;
        // A selection made before the containers existed (SelectedIndex in XAML) is not drawn by ListBoxItem;
        // put every segment in the right visual state once loaded and after each change.
        Loaded += (_, _) => RefreshStates();
        SelectionChanged += (_, _) => RefreshStates();
    }

    internal void RefreshStates()
    {
        for (var i = 0; i < Items.Count; i++)
        {
            (ContainerFromIndex(i) as SegmentedItem)?.SyncState();
        }
    }

    public bool IsStretched
    {
        get => (bool)GetValue(IsStretchedProperty);
        set => SetValue(IsStretchedProperty, value);
    }

    private static void OnStretchedChanged(DependencyObject d, DependencyPropertyChangedEventArgs e)
    {
        var s = (SegmentedControl)d;
        s.HorizontalAlignment = (bool)e.NewValue ? HorizontalAlignment.Stretch : HorizontalAlignment.Left;
    }

    protected override DependencyObject GetContainerForItemOverride() => new SegmentedItem();

    protected override bool IsItemItsOwnContainerOverride(object item) => item is SegmentedItem;

    // Preview (tunnelling) so the ListBox's own vertical-list key handling never sees the arrows.
    protected override void OnPreviewKeyDown(KeyRoutedEventArgs e)
    {
        var count = Items.Count;
        if (count == 0)
        {
            base.OnPreviewKeyDown(e);
            return;
        }
        var focusedIndex = FocusManager.GetFocusedElement(XamlRoot) is DependencyObject f ? IndexFromContainer(f) : -1;
        var current = focusedIndex >= 0 ? focusedIndex : Math.Max(SelectedIndex, 0);
        int? next = e.Key switch
        {
            VirtualKey.Left or VirtualKey.Up or VirtualKey.GamepadDPadLeft => FindEnabled(current, -1),
            VirtualKey.Right or VirtualKey.Down or VirtualKey.GamepadDPadRight => FindEnabled(current, +1),
            VirtualKey.Home => FindEnabled(-1, +1),
            VirtualKey.End => FindEnabled(count, -1),
            _ => null,
        };
        if (next is null)
        {
            base.OnPreviewKeyDown(e);
            return;
        }
        e.Handled = true;
        if (next.Value >= 0)
        {
            SelectedIndex = next.Value;
            (ContainerFromIndex(next.Value) as Control)?.Focus(FocusState.Keyboard);
        }
    }

    /// <summary>The next enabled index from <paramref name="from"/> in <paramref name="step"/> direction, or -1.</summary>
    private int FindEnabled(int from, int step)
    {
        for (var i = from + step; i >= 0 && i < Items.Count; i += step)
        {
            if (ContainerFromIndex(i) is not Control { IsEnabled: false })
            {
                return i;
            }
        }
        return -1;
    }

    protected override AutomationPeer OnCreateAutomationPeer() => new SegmentedPeer(this);

    private sealed partial class SegmentedPeer(SegmentedControl owner) : ListBoxAutomationPeer(owner)
    {
        protected override string GetClassNameCore() => nameof(SegmentedControl);

        protected override string GetLocalizedControlTypeCore() => "choice";
    }
}

/// <summary>One segment of a <see cref="SegmentedControl"/>; its template shows the raised "selected" pill.</summary>
public partial class SegmentedItem : ListBoxItem
{
    public SegmentedItem()
    {
        Loaded += (_, _) => SyncState();
        RegisterPropertyChangedCallback(IsSelectedProperty, (_, _) => SyncState());
    }

    /// <summary>
    /// Match the container to the control's selection. With SelectedIndex set in XAML before the containers exist,
    /// the container's own IsSelected can stay false while the control (and UI Automation) says it is selected.
    /// </summary>
    internal void SyncState()
    {
        var selected = IsSelected;
        if (ItemsControl.ItemsControlFromItemContainer(this) is SegmentedControl owner)
        {
            selected = owner.IndexFromContainer(this) == owner.SelectedIndex;
            if (IsSelected != selected)
            {
                IsSelected = selected;
            }
        }
        VisualStateManager.GoToState(this, selected ? "Selected" : "Normal", false);
    }

    protected override void OnApplyTemplate()
    {
        base.OnApplyTemplate();
        // An item selected before its template was applied (SelectedIndex set in XAML) would otherwise look unselected.
        VisualStateManager.GoToState(this, IsSelected ? "Selected" : "Normal", false);
        VisualStateManager.GoToState(this, IsEnabled ? "Enabled" : "Disabled", false);
    }
}

/// <summary>
/// Lays the segments out in one row. Each segment gets the width of the widest one; when the panel is given more
/// room than that (a stretched control) the segments share it equally.
/// </summary>
public partial class SegmentedPanel : Panel
{
    public static readonly DependencyProperty SpacingProperty = DependencyProperty.Register(
        nameof(Spacing), typeof(double), typeof(SegmentedPanel), new PropertyMetadata(2.0));

    public double Spacing
    {
        get => (double)GetValue(SpacingProperty);
        set => SetValue(SpacingProperty, value);
    }

    private int VisibleCount => Children.Count(c => c.Visibility == Visibility.Visible);

    protected override Size MeasureOverride(Size availableSize)
    {
        double maxW = 0, maxH = 0;
        foreach (var child in Children)
        {
            child.Measure(new Size(double.PositiveInfinity, availableSize.Height));
            maxW = Math.Max(maxW, child.DesiredSize.Width);
            maxH = Math.Max(maxH, child.DesiredSize.Height);
        }
        var n = VisibleCount;
        var natural = n == 0 ? 0 : maxW * n + Spacing * (n - 1);
        // Shrink (and let the text trim) when the row cannot fit.
        var width = double.IsInfinity(availableSize.Width) ? natural : Math.Min(natural, availableSize.Width);
        return new Size(width, maxH);
    }

    protected override Size ArrangeOverride(Size finalSize)
    {
        var n = VisibleCount;
        if (n == 0)
        {
            return finalSize;
        }
        var each = Math.Max(0, (finalSize.Width - Spacing * (n - 1)) / n);
        double x = 0;
        foreach (var child in Children)
        {
            if (child.Visibility != Visibility.Visible)
            {
                child.Arrange(new Rect(0, 0, 0, 0));
                continue;
            }
            child.Arrange(new Rect(x, 0, each, finalSize.Height));
            x += each + Spacing;
        }
        return finalSize;
    }
}
