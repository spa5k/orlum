// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Orlum.App.Controls;
using Orlum.App.Services;
using Orlum.Client;

namespace Orlum.App.Views;

/// <summary>
/// "Added on this PC": devices somebody, often the person's AI agent, added with a protocol pack. One being tried out
/// shows what it sends, where that comes from and how long it still runs, with Keep and Remove. Hidden without packs.
/// </summary>
public sealed partial class AddDevicePage
{
    private static readonly TimeSpan PacksInterval = TimeSpan.FromSeconds(10);

    private readonly StackPanel _packsSection = new() { Visibility = Visibility.Collapsed };
    private readonly SettingsGroup _packsList = new();
    private readonly Dictionary<string, SettingsExpanderRow> _packRows = [];
    private DispatcherQueueTimer? _packsTimer;
    private bool _loadingPacks;
    private bool _packBusy;
    private string _packsSignature = "";

    private void BuildPacks()
    {
        AutomationProperties.SetName(_packsList, "Added on this PC");
        _packsSection.Children.Add(new SectionHeader { Title = "Added on this PC" });
        _packsSection.Children.Add(_packsList);
        Body.Children.Add(_packsSection);
    }

    private void StartPacks()
    {
        // Nothing tells the app that a trial started or ran out, and the time left changes.
        _packsTimer = DispatcherQueue.CreateTimer();
        _packsTimer.Interval = PacksInterval;
        _packsTimer.Tick += (_, _) => LoadPacks();
        _packsTimer.Start();
        LoadPacks();
    }

    private void StopPacks()
    {
        _packsTimer?.Stop();
        _packsTimer = null;
    }

    private void LoadPacks() => LoadPacksAsync().SafeFireAndForget("Loading device packs");

    private async Task LoadPacksAsync()
    {
        if (_loadingPacks)
        {
            return;
        }
        _loadingPacks = true;
        IReadOnlyList<PackEntry> packs = [];
        try
        {
            if (App.Capabilities.Has(Capabilities.Packs) && App.Connection.Client is { IsConnected: true } client)
            {
                packs = (await client.ListPacksAsync(NavigationToken)).Packs;
            }
        }
        catch (OrlumException ex)
        {
            // Not worth a message: the list is tried again in a moment.
            AppLog.Error("Loading device packs", ex);
        }
        catch (OperationCanceledException)
        {
            return;
        }
        finally
        {
            _loadingPacks = false;
        }
        RebuildPacks(packs);
    }

    private void RebuildPacks(IReadOnlyList<PackEntry> packs)
    {
        // Only the line with the time changes most of the time: an open row stays open and keeps the focus.
        var signature = string.Join("|", packs.Select(p => $"{p.Id}:{p.State}:{p.Hash}:{p.Enabled}:{PackWords.Title(p)}")) + _packBusy;
        if (signature == _packsSignature)
        {
            foreach (var p in packs)
            {
                _packRows[p.Id].Description = PackWords.Line(p);
            }
            return;
        }
        _packsSignature = signature;
        var open = _packRows.Where(r => r.Value.IsExpanded).Select(r => r.Key).ToHashSet();
        _packRows.Clear();
        _packsList.Items.Clear();
        foreach (var p in packs)
        {
            var row = PackRow(p);
            row.IsExpanded = p.IsTrial || open.Contains(p.Id);
            _packRows[p.Id] = row;
            _packsList.Items.Add(row);
        }
        _packsSection.Visibility = packs.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
    }

    private SettingsExpanderRow PackRow(PackEntry pack)
    {
        var title = PackWords.Title(pack);
        var items = new List<object>
        {
            DetailsRow("What it sends", PackWords.WhatItSends(pack)),
            DetailsRow("Where that comes from", PackWords.Source(pack)),
        };
        var row = new SettingsExpanderRow
        {
            Header = title,
            Description = PackWords.Line(pack),
            Glyph = Glyphs.Devices,
        };
        if (PackCommand.CliPath is null)
        {
            if (pack.IsTrial)
            {
                items.Add(CommandRow("Keep it (in a terminal, as administrator)", $"orlum pack keep {pack.Id}"));
            }
            items.Add(CommandRow("Remove it (in a terminal, as administrator)", $"orlum pack remove {pack.Id}"));
        }
        else
        {
            var actions = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
            if (pack.IsTrial)
            {
                var keep = new Button { Content = "Keep", MinWidth = 80, IsEnabled = !_packBusy };
                AutomationProperties.SetName(keep, $"Keep {title}");
                keep.Click += (_, _) => KeepPackAsync(pack).SafeFireAndForget("Keeping a device pack");
                actions.Children.Add(keep);
            }
            var remove = new Button { Content = "Remove", MinWidth = 80, IsEnabled = !_packBusy };
            AutomationProperties.SetName(remove, $"Remove {title}");
            remove.Click += (_, _) => RemovePackAsync(pack).SafeFireAndForget("Removing a device pack");
            actions.Children.Add(remove);
            row.Content = actions;
        }
        row.Items = items;
        return row;
    }

    private Task KeepPackAsync(PackEntry pack) => ChangePackAsync(pack, () => PackCommand.KeepAsync(pack.Id),
        $"{PackWords.Title(pack)} is kept. Orlum uses it from now on.", "Couldn't keep it", "keep");

    private async Task RemovePackAsync(PackEntry pack)
    {
        if (!pack.IsTrial)
        {
            // A trial ends by itself anyway; a kept pack is a file that is gone afterwards.
            var dialog = new ContentDialog
            {
                XamlRoot = XamlRoot,
                RequestedTheme = ActualTheme,
                Title = $"Remove {PackWords.Title(pack)}?",
                Content = new TextBlock
                {
                    Text = "Orlum stops controlling the device and deletes the file that describes it.",
                    TextWrapping = TextWrapping.Wrap,
                },
                PrimaryButtonText = "Remove",
                CloseButtonText = "Cancel",
                DefaultButton = ContentDialogButton.Close,
            };
            if (await dialog.ShowAsync() != ContentDialogResult.Primary)
            {
                return;
            }
        }
        await ChangePackAsync(pack, () => PackCommand.RemoveAsync(pack.Id),
            $"{PackWords.Title(pack)} is removed.", "Couldn't remove it", "remove");
    }

    private async Task ChangePackAsync(PackEntry pack, Func<Task<PackCommandResult>> change, string done, string failed, string verb)
    {
        if (_packBusy)
        {
            return;
        }
        _packBusy = true;
        foreach (var button in _packRows.Values.Select(r => r.Content).OfType<StackPanel>().SelectMany(p => p.Children).OfType<Button>())
        {
            button.IsEnabled = false;
        }
        var result = await change();
        _packBusy = false;
        _packsSignature = ""; // the buttons are built again, enabled
        await LoadPacksAsync();
        if (result == PackCommandResult.Done)
        {
            App.Shell.Announce(done);
        }
        else if (result == PackCommandResult.Failed)
        {
            App.Shell.ShowMessage(InfoBarSeverity.Error, failed,
                $"To see why, run \"orlum pack {verb} {pack.Id}\" in a terminal that runs as administrator.");
        }
    }
}
