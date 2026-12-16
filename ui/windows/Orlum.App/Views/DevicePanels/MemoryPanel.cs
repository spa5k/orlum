// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.ComponentModel;
using Orlum.App.Controls;
using Orlum.App.Services;
using Orlum.App.Views.Sections;
using Orlum.Client;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace Orlum.App.Views.DevicePanels;

/// <summary>
/// All memory sticks on one page ("Memory"). The sticks stand side by side in their live colours, then one Lighting
/// section: with several sticks its first card chooses what to change (all sticks together, or one stick on its own,
/// also by clicking the stick), and the one lighting editor below changes exactly that. Facts that are the same on
/// every stick are said once.
/// </summary>
internal sealed class MemoryPanel : DevicePanel
{
    private const int All = -1;

    private readonly List<DeviceItem> _sticks = [];
    private readonly List<PreviewFrame> _frames = [];
    private readonly ContentControl _editorHost = new() { HorizontalContentAlignment = HorizontalAlignment.Stretch, IsTabStop = false, Margin = new Thickness(0, 4, 0, 0) };
    private MemorySticksView? _view;
    private ComboBox? _chooser;
    private LightingEditor? _editor;
    private int _chosen = All;
    private bool _choosing;

    public MemoryPanel(DevicePanelContext context)
        : base(context)
    {
    }

    public override bool ShowsHeaderPicture => _view is null;

    /// <summary>Sticks whose lights can be changed now.</summary>
    private List<DeviceItem> Working => _sticks.Where(s => s.Status == DeviceStatus.Ok && s.Zones.Count > 0).ToList();

    protected override bool Build(DevicePagePlan plan)
    {
        _sticks.AddRange(Context.Devices.OrderBy(d => d.Id, StringComparer.Ordinal));
        foreach (var stick in _sticks)
        {
            _frames.Add(new PreviewFrame());
            stick.PropertyChanged += OnStickChanged;
        }
        Art.ShowCallouts = false;
        Context.Stage.Content = BuildStage();

        var working = Working;
        if (working.Count > 0 && plan.Sections.Any(s => s.Kind == DeviceSectionKind.Lighting))
        {
            var remembered = Context.Memory.MemoryStick is { } id ? working.FindIndex(s => s.Id == id) : All;
            _chosen = working.Count > 1 ? remembered : All;
            var section = new StackPanel();
            section.Children.Add(new SectionHeader { Title = "Lighting" });
            if (working.Count > 1)
            {
                section.Children.Add(BuildChooser(working));
            }
            section.Children.Add(_editorHost);
            Context.AddTo(Context.Sections, new BuiltSection("lighting", "Lighting", section));
            ShowEditor();
        }
        foreach (var section in plan.Sections.Where(s => s.Kind is not (DeviceSectionKind.Lighting or DeviceSectionKind.Battery)))
        {
            foreach (var built in PropertySections.Build(section, Device.Id, Kind, Context.Bindings))
            {
                Context.AddTo(Context.Sections, built);
            }
        }
        UpdateLook();
        return true;
    }

    // ------------------------------------------------------------------ the sticks

    private Card BuildStage()
    {
        _view = new MemorySticksView { Margin = new Thickness(0, 4, 0, 0) };
        _view.SetSticks(
            _sticks.Select((_, i) => LightGroupWords.Stick(i)).ToList(),
            _sticks.Select(s => s.Status == DeviceStatus.Ok ? null : DeviceNotice.StatusWords(s.Status, s.Kind, s.Id)).ToList(),
            _sticks.Select(s => Working.Count > 1 && Working.Contains(s)).ToList());
        // Clicking a stick changes it on its own; clicking it again goes back to all sticks.
        _view.StickInvoked += (_, i) =>
        {
            var at = Working.IndexOf(_sticks[i]);
            if (at >= 0)
            {
                Choose(at == _chosen ? All : at);
            }
        };
        AutomationProperties.SetName(_view, "Memory sticks");

        var facts = UiFactory.Caption(LightGroupWords.Sticks(_sticks.Select(s => s.Zones.Sum(z => z.LedCount)).ToList()));
        facts.HorizontalAlignment = HorizontalAlignment.Center;
        facts.Margin = new Thickness(0, 10, 0, 0);

        var panel = new StackPanel();
        panel.Children.Add(_view);
        panel.Children.Add(facts);
        var card = new Card { Content = panel, Padding = new Thickness(16, 20, 16, 16) };
        AutomationProperties.SetName(card, "Memory sticks");
        Context.Register("sticks", "Memory sticks", card);
        return card;
    }

    private void OnStickChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName is nameof(DeviceItem.Source) or nameof(DeviceItem.Brightness))
        {
            UpdateLook();
        }
    }

    // ------------------------------------------------------------------ what to change

    private SettingsGroup BuildChooser(List<DeviceItem> working)
    {
        _chooser = new ComboBox { MinWidth = 200 };
        _chooser.Items.Add(new ComboBoxItem { Content = working.Count == 2 ? "Both sticks together" : "All sticks together" });
        foreach (var stick in working)
        {
            _chooser.Items.Add(new ComboBoxItem { Content = LightGroupWords.Stick(_sticks.IndexOf(stick)) });
        }
        _chooser.SelectedIndex = _chosen + 1;
        _chooser.SelectionChanged += (_, _) =>
        {
            if (!_choosing && _chooser.SelectedIndex >= 0)
            {
                Choose(_chooser.SelectedIndex - 1);
            }
        };
        var group = new SettingsGroup();
        AutomationProperties.SetName(group, "Sticks to change");
        group.Items.Add(new SettingsRow
        {
            Header = "Change",
            Description = "All sticks at once, or one stick on its own",
            Glyph = NavigationModel.KindGlyph(DeviceKinds.Dram),
            Content = _chooser,
        });
        return group;
    }

    /// <summary>Change all sticks (<see cref="All"/>) or the working stick at <paramref name="index"/>.</summary>
    private void Choose(int index)
    {
        if (index < All || index == _chosen)
        {
            return;
        }
        _chosen = index;
        var working = Working;
        Context.Memory.MemoryStick = index == All ? null : working[index].Id;
        if (_chooser is not null)
        {
            _choosing = true;
            _chooser.SelectedIndex = index + 1;
            _choosing = false;
        }
        ShowEditor();
        App.Shell.Announce(index == All ? "Changing all sticks" : $"Changing {LightGroupWords.Stick(_sticks.IndexOf(working[index]))} on its own");
    }

    private void ShowEditor()
    {
        var working = Working;
        if (_chosen >= working.Count)
        {
            _chosen = All;
        }
        var devices = _chosen == All ? working : [working[_chosen]];
        _editor?.Dispose();
        _editor = new LightingEditor(devices, string.Join(",", devices.Select(d => d.Id)), new LightingEditorOptions
        {
            Noun = devices.Count == 1 && working.Count > 1 ? "stick" : "memory",
            MixedLooks = "Each stick has its own look. Choose one to use it on all of them.",
        });
        _editorHost.Content = _editor.Group;
        if (_view is not null)
        {
            _view.Selected = _chosen == All ? All : _sticks.IndexOf(working[_chosen]);
        }
    }

    // ------------------------------------------------------------------ live state

    public override void UpdateLook()
    {
        if (_view is null)
        {
            return;
        }
        for (var i = 0; i < _sticks.Count; i++)
        {
            var s = _sticks[i];
            _view.SetDescription(i, s.Status == DeviceStatus.Ok ? DevicePreview.Describe(s.Source, App.Store.Effects) : DeviceNotice.StatusWords(s.Status, s.Kind, s.Id));
        }
    }

    /// <summary>The header covers every stick: a stick that isn't working, and their look when they share one.</summary>
    public override void UpdateHeader(DeviceHeader header)
    {
        var failed = _sticks.Where(s => s.Status != DeviceStatus.Ok).ToList();
        if (failed.Count > 0 && failed.Count < _sticks.Count)
        {
            var names = string.Join(" and ", failed.Select(s => LightGroupWords.Stick(_sticks.IndexOf(s))));
            header.SetFact("status", Glyphs.Warning, "Connected", $"{names} not responding", StatusKind.Warning);
        }
        var working = Working;
        if (working.Count < 2)
        {
            return;
        }
        var looks = working.Select(s => DevicePreview.Describe(s.Source, App.Store.Effects)).Distinct(StringComparer.Ordinal).ToList();
        header.SetFact("lights", Glyphs.Lighting, "Lights", looks.Count == 1 ? looks[0] : "Different on each stick");
    }

    public override void RenderPreview(double timeSeconds)
    {
        if (_view is null)
        {
            return;
        }
        for (var i = 0; i < _sticks.Count; i++)
        {
            var s = _sticks[i];
            var lit = s.Status == DeviceStatus.Ok && s.Source is not OffSource;
            var shown = lit ? 0.45f + 0.55f * Math.Clamp(s.Brightness, 0f, 1f) : 0f;
            _frames[i].Render(s.Zones, lit ? s.Source : null, shown, timeSeconds);
            _view.SetColors(i, _frames[i].All);
        }
    }

    protected override void Dispose(bool disposing)
    {
        if (disposing)
        {
            foreach (var stick in _sticks)
            {
                stick.PropertyChanged -= OnStickChanged;
            }
            _editor?.Dispose();
            _editor = null;
        }
        base.Dispose(disposing);
    }
}
