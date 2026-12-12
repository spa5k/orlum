// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Microsoft.UI;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;

namespace Lightsmith.Design.Screens;

/// <summary>Scenes: create, edit, rename and delete; each card previews its lights and fan mode. Plus plain-words automation.</summary>
public sealed class ScenesScreen : Screen
{
    private static readonly string[] Glyphs = ["", "", "", "", "", "", "", ""];

    private readonly StackPanel _content = new();
    private readonly List<LedStrip> _previews = [];

    public ScenesScreen() : base("Scenes", "One click sets your lights and fans.")
    {
        var add = new Button { Content = Ui.H(8, Ui.Icon("", 12, Pal.OnAccent), Ui.T("New scene", 14, Pal.OnAccent)), Style = (Style)Application.Current.Resources["AccentButtonStyle"] };
        add.Named("New scene");
        add.Click += async (_, _) => await NewScene();
        HeaderRight(add);

        Add(_content);
        Build();
        State.Changed += Build;
        Frame((t, _) => { foreach (var p in _previews) p.Paint(t); });
    }

    public override void Dispose()
    {
        State.Changed -= Build;
        base.Dispose();
    }

    /// <summary>A small live preview of a scene's lights.</summary>
    public static LedStrip Preview(Scene scene, int lights, double height) =>
        new(() => lights, (pos, t) => scene.LightsOn ? Light.Sample(scene.Light, pos, t, State.CpuTemp, scene.Brightness, 45) : default, height);

    private void Build()
    {
        _content.Children.Clear();
        _previews.Clear();

        var grid = new AutoGrid { MinItemWidth = 240, MaxColumns = 3 };
        grid.Margin = new Thickness(0, 24, 0, 0);
        foreach (var scene in State.Scenes) grid.Children.Add(SceneCard(scene));
        _content.Children.Add(grid);
        if (State.Scenes.Count == 0)
            _content.Children.Add(Ui.Card(Ui.T("No scenes yet. Press \"New scene\" to save how your lights and fans are set right now.", 13, Pal.Text2, wrap: true)));

        // ---- Automation ----
        _content.Children.Add(Ui.Section("Automation", "Optional. Let Lightsmith switch things for you."));
        var rows = new List<FrameworkElement>();
        foreach (var a in State.Automations)
            rows.Add(new RowView(a.Text, a.Detail, Ui.Toggle(a.On, v => a.On = v), a.Glyph));
        _content.Children.Add(Ui.Rows([.. rows]));
        _content.Children.Add(Ui.T("In this sample the automations are for show: they don't run.", 12, Pal.Text3, wrap: true).Mar(16, 8, 16, 0));
    }

    private Border SceneCard(Scene scene)
    {
        bool on = State.CurrentScene == scene;
        var strip = Preview(scene, 22, 14);
        _previews.Add(strip);

        var badge = new Border
        {
            Width = 20, Height = 20, CornerRadius = new CornerRadius(10), Background = Ui.B(Pal.Accent),
            Child = Ui.Icon("", 12, Pal.OnAccent), Visibility = on ? Visibility.Visible : Visibility.Collapsed,
        };
        var title = Ui.G("A,*,A", 10, Ui.Icon(scene.Glyph, 18, on ? Pal.Accent : Pal.Text2), Ui.T(scene.Name, 15, semi: true), badge);

        string lights = !scene.LightsOn || scene.Light.Fx == Fx.Off ? "Lights off"
            : scene.Light.Fx switch
            {
                Fx.Solid => $"{Swatch.NameOf(scene.Light.Color)} · {scene.Brightness:0}%",
                Fx.Cycle or Fx.Temperature => $"{State.FxNames[(int)scene.Light.Fx]} · {scene.Brightness:0}%",
                _ => $"{Swatch.NameOf(scene.Light.Color)} · {State.FxNames[(int)scene.Light.Fx]} · {scene.Brightness:0}%",
            };
        var facts = Ui.V(4,
            Ui.H(8, Ui.Icon("", 13, Pal.Text3), Ui.T(lights, 12, Pal.Text2)),
            Ui.H(8, FanMark(scene.FanPreset), Ui.T($"{State.FanPresetNames[Math.Clamp(scene.FanPreset, 0, 2)]} fans", 12, Pal.Text2)));

        var menu = new MenuFlyout { Placement = FlyoutPlacementMode.BottomEdgeAlignedRight };
        var edit = new MenuFlyoutItem { Text = "Edit or rename", Icon = new FontIcon { Glyph = "" } };
        edit.Click += async (_, _) => await EditScene(scene, isNew: false);
        var copy = new MenuFlyoutItem { Text = "Duplicate", Icon = new FontIcon { Glyph = "" } };
        copy.Click += (_, _) =>
        {
            State.Scenes.Insert(State.Scenes.IndexOf(scene) + 1, new Scene
            {
                Name = scene.Name + " copy", Glyph = scene.Glyph, LightsOn = scene.LightsOn, Light = scene.Light.Clone(), Brightness = scene.Brightness, FanPreset = scene.FanPreset,
            });
            State.Notify();
        };
        var delete = new MenuFlyoutItem { Text = "Delete", Icon = new FontIcon { Glyph = "" } };
        delete.Click += async (_, _) => await DeleteScene(scene);
        menu.Items.Add(edit);
        menu.Items.Add(copy);
        menu.Items.Add(new MenuFlyoutSeparator());
        menu.Items.Add(delete);
        var more = new Button
        {
            Content = Ui.Icon("", 14, Pal.Text2), Width = 32, Height = 32, Padding = new Thickness(0), Flyout = menu,
            Background = Ui.B(Colors.Transparent), BorderThickness = new Thickness(0), VerticalAlignment = VerticalAlignment.Bottom,
        };
        more.Named($"More options for {scene.Name}");
        ToolTipService.SetToolTip(more, "Edit, duplicate or delete");
        more.Tapped += (_, e) => e.Handled = true;

        var inner = Ui.V(14, Ui.Well(strip, 6), title, Ui.G("*,A", 8, facts, more));
        var card = new Border
        {
            Child = inner,
            Padding = new Thickness(on ? 15 : 16, on ? 15 : 16, on ? 11 : 12, on ? 11 : 12),
            CornerRadius = new CornerRadius(8),
            BorderThickness = new Thickness(on ? 2 : 1),
            BorderBrush = Ui.B(on ? Pal.Accent : Pal.CardStroke),
        };
        card.Named($"Scene {scene.Name}");
        Ui.Clickable(card, () => State.ApplyScene(scene), () => Pal.Card, () => Pal.Mix(Pal.Card, Pal.Text, 0.04));
        return card;
    }

    /// <summary>Three small bars that show the fan mode at a glance: one for quiet, three for performance.</summary>
    private static FrameworkElement FanMark(int preset)
    {
        var g = Ui.H(2);
        for (int i = 0; i < 3; i++)
        {
            g.Children.Add(new Border
            {
                Width = 3, Height = 5 + i * 3, CornerRadius = new CornerRadius(1), VerticalAlignment = VerticalAlignment.Bottom,
                Background = Ui.B(i <= preset ? Pal.Text2 : Pal.Inset),
            });
        }
        g.Width = 13;
        g.Height = 12;
        g.VerticalAlignment = VerticalAlignment.Center;
        return g;
    }

    private async Task NewScene()
    {
        var scene = new Scene
        {
            Name = "My scene", Glyph = Glyphs[3], LightsOn = State.LightsOn, Light = State.Shared.Clone(),
            Brightness = Math.Round(State.Brightness), FanPreset = Math.Max(0, State.FanPreset),
        };
        if (!await EditScene(scene, isNew: true)) return;
        State.Scenes.Add(scene);
        State.ApplyScene(scene);
    }

    private async Task<bool> EditScene(Scene scene, bool isNew)
    {
        var draft = scene.Light.Clone();
        string glyph = scene.Glyph;
        double brightness = scene.Brightness;
        int fans = Math.Clamp(scene.FanPreset, 0, 2);
        bool lightsOn = scene.LightsOn && draft.Fx != Fx.Off;
        if (draft.Fx == Fx.Off) draft.Fx = Fx.Solid;

        var name = new TextBox { Text = scene.Name, Header = "Name", MaxLength = 24, PlaceholderText = "Scene name" };
        name.Named("Scene name");
        name.Loaded += (_, _) => { name.Focus(FocusState.Programmatic); name.SelectAll(); };

        var icons = Ui.H(4);
        var iconButtons = new List<ToggleButton>();
        foreach (string gl in Glyphs)
        {
            var b = new ToggleButton { Content = Ui.Icon(gl, 16), Width = 40, Height = 40, Padding = new Thickness(0), IsChecked = gl == glyph };
            b.Click += (_, _) =>
            {
                glyph = gl;
                foreach (var other in iconButtons) other.IsChecked = ReferenceEquals(other, b);
            };
            iconButtons.Add(b);
            icons.Children.Add(b);
        }

        var preview = new LedStrip(() => 30, (pos, t) => lightsOn ? Light.Sample(draft, pos, t, State.CpuTemp, brightness, 45) : default, 14);
        var editor = new LightEditor(() => draft, () => { }, compact: true);
        var brightnessRow = Ui.G("*,A", 12, Ui.T("Brightness"), Ui.SlideWithValue(5, 100, brightness, v => $"{v:0}%", v => brightness = v, 180));
        var lightBody = Ui.V(12, editor, brightnessRow);
        lightBody.Visibility = lightsOn ? Visibility.Visible : Visibility.Collapsed;
        var lightsRow = Ui.G("*,A", 12, Ui.T("Lights on"), Ui.Toggle(lightsOn, v =>
        {
            lightsOn = v;
            lightBody.Visibility = v ? Visibility.Visible : Visibility.Collapsed;
        }, "Lights on"));
        var fanRow = Ui.G("*,A", 12, Ui.T("Fans"), new Segmented(State.FanPresetNames, fans));
        ((Segmented)fanRow.Children[1]).Changed += i => fans = i;

        var body = Ui.V(16, Ui.Well(preview, 8), name, Ui.V(6, Ui.Label("Icon"), icons), Ui.Divider(), lightsRow, lightBody, Ui.Divider(), fanRow);
        body.Width = 420;

        var timer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(33) };
        timer.Tick += (_, _) => preview.Paint(State.Seconds);
        timer.Start();

        var dialog = new ContentDialog
        {
            Title = isNew ? "New scene" : "Edit scene",
            Content = new ScrollViewer { Content = body, VerticalScrollBarVisibility = ScrollBarVisibility.Auto, Padding = new Thickness(0, 0, 16, 0) },
            PrimaryButtonText = "Save",
            CloseButtonText = "Cancel",
            DefaultButton = ContentDialogButton.Primary,
            XamlRoot = Root.XamlRoot,
            RequestedTheme = Window.CurrentTheme,
        };
        var result = await dialog.ShowAsync();
        timer.Stop();
        if (result != ContentDialogResult.Primary) return false;

        scene.Name = string.IsNullOrWhiteSpace(name.Text) ? "My scene" : name.Text.Trim();
        scene.Glyph = glyph;
        scene.LightsOn = lightsOn;
        scene.Light = draft;
        scene.Brightness = Math.Round(brightness);
        scene.FanPreset = fans;
        if (!isNew)
        {
            if (State.CurrentScene == scene) State.ApplyScene(scene); else State.Notify();
        }
        return true;
    }

    private async Task DeleteScene(Scene scene)
    {
        var dialog = new ContentDialog
        {
            Title = $"Delete \"{scene.Name}\"?",
            Content = "Your lights and fans stay as they are. You can always make a new scene.",
            PrimaryButtonText = "Delete",
            CloseButtonText = "Cancel",
            DefaultButton = ContentDialogButton.Close,
            XamlRoot = Root.XamlRoot,
            RequestedTheme = Window.CurrentTheme,
        };
        if (await dialog.ShowAsync() != ContentDialogResult.Primary) return;
        State.Scenes.Remove(scene);
        if (State.CurrentScene == scene) State.CurrentScene = null;
        State.Notify();
    }
}
