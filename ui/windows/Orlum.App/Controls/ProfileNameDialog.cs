// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Services;
using Orlum.Client;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;

namespace Orlum.App.Controls;

/// <summary>
/// The dialog that asks for a profile name: saving the current look (where a name that is taken offers to replace that
/// profile) and renaming (where a taken name can't be used).
/// </summary>
public static class ProfileNameDialog
{
    /// <summary>What to do with a name another profile already has.</summary>
    public enum Taken
    {
        /// <summary>Allowed (older callers).</summary>
        Ignore,

        /// <summary>Say so and offer to replace that profile.</summary>
        Replace,

        /// <summary>Say so and don't allow it.</summary>
        Refuse,
    }

    /// <summary>Ask for a profile name; null when cancelled.</summary>
    /// <param name="owner">The element the dialog opens over (its XAML root and theme).</param>
    /// <param name="withHeader">Show "Profile name" above the box, focus it and select its text when the dialog opens.</param>
    /// <param name="taken">How to treat a name another profile has.</param>
    /// <param name="except">The profile being renamed (its own name is not "taken").</param>
    public static async Task<string?> AskAsync(FrameworkElement owner, string title, string hint, string initial, string primary, bool withHeader,
        Taken taken = Taken.Ignore, string? except = null)
    {
        const string label = "Profile name";
        var box = new TextBox { Text = initial, PlaceholderText = "For example: Movie night", MaxLength = 48 };
        if (withHeader)
        {
            box.Header = label;
        }
        AutomationProperties.SetName(box, label);
        var note = new TextBlock { TextWrapping = TextWrapping.Wrap, Style = UiFactory.S(Res.TextStyle.Caption), Visibility = Visibility.Collapsed };
        ThemeBrushes.Bind(note, TextBlock.ForegroundProperty, Res.Brush.Warn);
        AutomationProperties.SetLiveSetting(note, AutomationLiveSetting.Polite);
        var content = new StackPanel { Spacing = 8, MinWidth = 320 };
        content.Children.Add(new TextBlock { Text = hint, TextWrapping = TextWrapping.Wrap, Style = UiFactory.S(Res.TextStyle.Caption) });
        content.Children.Add(box);
        content.Children.Add(note);
        var dialog = Create(owner, title, content, primary);

        void Check()
        {
            var text = box.Text.Trim();
            var other = taken == Taken.Ignore ? null
                : ProfileWords.SameName(text, App.Store.Profiles.Select(p => (p.Name, ProfileService.DisplayName(p))), except);
            var same = other is not null;
            var shown = App.Store.Profiles.FirstOrDefault(p => p.Name == other) is { } o ? ProfileService.DisplayName(o) : text;
            note.Text = !same ? ""
                : taken == Taken.Replace ? $"There's already a profile called {shown}. Saving replaces it with how your lights look now."
                : $"There's already a profile called {shown}. Choose another name.";
            note.Visibility = same ? Visibility.Visible : Visibility.Collapsed;
            dialog.PrimaryButtonText = same && taken == Taken.Replace ? "Replace" : primary;
            dialog.IsPrimaryButtonEnabled = text.Length > 0 && !(same && taken == Taken.Refuse);
            if (same && FrameworkElementAutomationPeer.FromElement(note) is { } peer)
            {
                peer.RaiseAutomationEvent(AutomationEvents.LiveRegionChanged);
            }
        }
        Check();
        box.TextChanged += (_, _) => Check();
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

    /// <summary>
    /// Ask for a name and save how the lights look now as a profile. A name that another profile has replaces that profile
    /// (its icon and place are kept). Returns the saved profile's name, or null when cancelled or it failed (the
    /// error is shown).
    /// </summary>
    public static async Task<string?> SaveCurrentAsync(FrameworkElement owner)
    {
        var name = await AskAsync(owner, "Save current look as a profile", "Saves how all your lights look right now.",
            "", "Save", withHeader: true, Taken.Replace);
        if (name is null)
        {
            return null;
        }
        if (ProfileWords.SameName(name, App.Store.Profiles.Select(p => (p.Name, ProfileService.DisplayName(p)))) is { } existing)
        {
            try
            {
                // Metadata (name, icon, order) is kept when it is left out on overwrite.
                await App.Connection.RequireClient().SaveProfileAsync(existing, overwrite: true);
                return existing;
            }
            catch (OrlumException ex)
            {
                App.Shell.ShowError($"Couldn't save {name}", ex);
                return null;
            }
        }
        return await ProfileService.SaveCurrentAsync(name);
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
