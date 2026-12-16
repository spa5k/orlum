// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace Orlum.App.Controls;

/// <summary>The dialog that asks for a scene name (save the current lighting, rename a scene).</summary>
public static class SceneNameDialog
{
    /// <summary>Ask for a scene name; null when cancelled.</summary>
    /// <param name="owner">The element the dialog opens over (its XAML root and theme).</param>
    /// <param name="withHeader">Show "Scene name" above the box, focus it and select its text when the dialog opens.</param>
    public static async Task<string?> AskAsync(FrameworkElement owner, string title, string hint, string initial, string primary, bool withHeader)
    {
        const string label = "Scene name";
        var box = new TextBox { Text = initial, PlaceholderText = "For example: Movie night", MaxLength = 48 };
        if (withHeader)
        {
            box.Header = label;
        }
        AutomationProperties.SetName(box, label);
        var content = new StackPanel { Spacing = 8 };
        content.Children.Add(new TextBlock { Text = hint, TextWrapping = TextWrapping.Wrap, Style = UiFactory.S(Res.TextStyle.Caption) });
        content.Children.Add(box);
        var dialog = Create(owner, title, content, primary);
        dialog.IsPrimaryButtonEnabled = !string.IsNullOrWhiteSpace(initial);
        box.TextChanged += (_, _) => dialog.IsPrimaryButtonEnabled = !string.IsNullOrWhiteSpace(box.Text);
        if (withHeader)
        {
            dialog.Opened += (_, _) =>
            {
                box.Focus(FocusState.Programmatic);
                box.SelectAll();
            };
        }
        var result = await dialog.ShowAsync();
        return result == ContentDialogResult.Primary && !string.IsNullOrWhiteSpace(box.Text) ? box.Text.Trim() : null;
    }

    /// <summary>A dialog with a primary button and Cancel, over <paramref name="owner"/>.</summary>
    public static ContentDialog Create(FrameworkElement owner, string title, object content, string primary) => new()
    {
        XamlRoot = owner.XamlRoot,
        Title = title,
        Content = content,
        PrimaryButtonText = primary,
        CloseButtonText = "Cancel",
        DefaultButton = ContentDialogButton.Primary,
        RequestedTheme = owner.ActualTheme,
    };
}
