// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Globalization;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using Windows.Foundation;
using XPath = Microsoft.UI.Xaml.Shapes.Path;

namespace Orlum.Design.Screens;

/// <summary>Add a device and help: a scan with a list of what was found, "my device isn't listed", and troubleshooting.</summary>
public sealed class AddDeviceScreen : Screen
{
    private static readonly (string Glyph, string Name, string Model, string Link, string Tag)[] Devices =
    [
        ("", "Mouse", "SC900 Pro", "Wireless", "mouse"),
        ("", "Keyboard", "Sample keyboard", "USB", "keyboard"),
        ("", "Headset", "HyperX Cloud Alpha Wireless", "Wireless", "headset"),
        ("", "Microphone", "Razer Seiren V3 Mini", "USB", "mic"),
        ("", "Motherboard", "MSI MAG X870E Tomahawk", "Inside this PC", "pc"),
        ("", "Graphics card", "Gigabyte GeForce RTX 5070 Ti", "Inside this PC", "gpu"),
    ];

    private const double ScanSeconds = 3.6;
    private static bool _scannedOnce;

    private readonly RotateTransform _sweep = new() { CenterX = 60, CenterY = 60 };
    private readonly Ellipse _pulse = new() { Width = 120, Height = 120, StrokeThickness = 1.5 };
    private readonly ScaleTransform _pulseScale = new() { CenterX = 60, CenterY = 60 };
    private readonly XPath _sweepArc;
    private readonly FontIcon _centre = Ui.Icon("", 20);
    private readonly TextBlock _title = Ui.Big("", 20);
    private readonly TextBlock _text = Ui.T("", 13, Pal.Text2, wrap: true);
    private readonly Button _scan = new() { MinWidth = 120 };
    private readonly StackPanel _list = new();
    private readonly Border _listCard;
    private readonly (Grid Root, Border Fill) _progress = Ui.Bar(0, 220, Pal.Accent, 4);
    private bool _scanning;
    private double _elapsed;
    private int _shown;

    public AddDeviceScreen() : base("Add a device", "Orlum finds most devices on its own. Plug yours in, then scan.")
    {
        // ---- Scan ----
        var radar = new Canvas { Width = 120, Height = 120 };
        foreach (double size in new[] { 120d, 84, 48 })
        {
            var ring = new Ellipse { Width = size, Height = size, Stroke = Ui.B(Pal.Divider), StrokeThickness = 1 };
            Canvas.SetLeft(ring, 60 - size / 2);
            Canvas.SetTop(ring, 60 - size / 2);
            radar.Children.Add(ring);
        }
        _pulse.Stroke = Ui.B(Pal.Accent);
        _pulse.RenderTransform = _pulseScale;
        _pulse.Opacity = 0;
        radar.Children.Add(_pulse);
        var fig = new PathFigure { StartPoint = new Point(60, 1), IsClosed = false };
        fig.Segments.Add(new ArcSegment { Point = new Point(119, 60), Size = new Size(59, 59), SweepDirection = SweepDirection.Clockwise });
        var geo = new PathGeometry();
        geo.Figures.Add(fig);
        _sweepArc = new XPath { Data = geo, Stroke = Ui.B(Pal.Accent), StrokeThickness = 3, StrokeStartLineCap = PenLineCap.Round, StrokeEndLineCap = PenLineCap.Round, RenderTransform = _sweep, Opacity = 0 };
        radar.Children.Add(_sweepArc);
        var hub = new Border { Width = 44, Height = 44, CornerRadius = new CornerRadius(22), Background = Ui.B(Pal.Inset), Child = _centre };
        Canvas.SetLeft(hub, 38);
        Canvas.SetTop(hub, 38);
        radar.Children.Add(hub);

        _scan.Click += (_, _) => StartScan();
        _scan.Named("Scan for devices");
        _progress.Root.HorizontalAlignment = HorizontalAlignment.Left;
        var words = Ui.V(6, _title, _text, _progress.Root.Mar(0, 6, 0, 0));
        words.VerticalAlignment = VerticalAlignment.Center;
        Add(Ui.Card(Ui.G("A,*,A", 24, radar, words, _scan), 24).Mar(0, 24, 0, 0));

        // ---- Found ----
        _listCard = Ui.Card(_list, 0);
        _listCard.Margin = new Thickness(0, 12, 0, 0);
        Add(_listCard);

        // ---- Not listed ----
        var sent = Ui.T("", 13, Pal.Good, wrap: true);
        sent.Visibility = Visibility.Collapsed;
        var send = new Button { Content = "Send a report", Style = (Style)Application.Current.Resources["AccentButtonStyle"] };
        send.Named("Send a report");
        send.Click += (_, _) =>
        {
            send.IsEnabled = false;
            send.Content = "Report ready";
            sent.Text = "Thanks. In the real app this sends the list of connected devices to the Orlum team. This sample sends nothing.";
            sent.Visibility = Visibility.Visible;
        };
        var steps = Ui.V(16,
            Step(1, "Check the cable or wireless receiver", "Unplug it, wait a few seconds and plug it back in. Try another USB port if you can."),
            Step(2, "Close other lighting apps", "Apps from the device's maker can keep the device busy, so Orlum can't reach it."),
            Step(3, "Scan again", "Press \"Scan again\" at the top of this page."),
            Step(4, "Still missing? Tell us about it", "Send a report with the names of your connected devices, so support for yours can be added."),
            Ui.H(16, send, sent).Mar(40, 0, 0, 0));
        ((StackPanel)steps.Children[4]).Orientation = Orientation.Vertical;
        var missing = new Expander
        {
            Header = Ui.H(12, Ui.Icon("", 16, Pal.Text2), Ui.T("My device isn't listed")),
            Content = steps, HorizontalAlignment = HorizontalAlignment.Stretch, HorizontalContentAlignment = HorizontalAlignment.Stretch,
            Padding = new Thickness(20), Margin = new Thickness(0, 12, 0, 0),
        };
        missing.Named("My device isn't listed");
        Add(missing);

        // ---- Troubleshooting ----
        Add(Ui.Section("Troubleshooting", "Quick answers to the most common problems."));
        var help = new AutoGrid { MinItemWidth = 280, MaxColumns = 2 };
        help.Children.Add(HelpCard("", "The lights show the wrong colours", "Open Cooling & lights and check the number of lights on each strip. If the count is too high or too low, colours and effects won't line up."));
        help.Children.Add(HelpCard("", "A wireless device keeps dropping out", "Move its receiver closer, ideally to a port on the front of your PC, and check the battery level on the device's page."));
        help.Children.Add(HelpCard("", "The lights stay on when the PC sleeps", "Add the \"Turn lights off\" automation in Scenes, or switch to the Lights off scene before you leave."));
        help.Children.Add(HelpCard("", "The fans are too loud", "Choose Quiet under Cooling & lights. The fans will still speed up when your PC gets hot."));
        Add(help);

        if (_scannedOnce) ShowDone(animate: false); else StartScan();
        Frame(Tick);
    }

    private static FrameworkElement Step(int number, string title, string text)
    {
        var badge = new Border
        {
            Width = 24, Height = 24, CornerRadius = new CornerRadius(12), Background = Ui.B(Pal.AccentSoft), VerticalAlignment = VerticalAlignment.Top,
            Child = Ui.T(number.ToString(CultureInfo.CurrentCulture), 12, Pal.Accent, semi: true).Center(),
        };
        return Ui.G("A,*", 16, badge, Ui.V(2, Ui.T(title, 14, wrap: true), Ui.T(text, 12, Pal.Text2, wrap: true)));
    }

    private static Border HelpCard(string glyph, string title, string text)
    {
        var body = Ui.V(4, Ui.T(title, 14, semi: true, wrap: true), Ui.T(text, 12, Pal.Text2, wrap: true));
        return Ui.Card(Ui.G("A,*", 16, Ui.Plate(glyph, 36, Pal.Text2).Mar(0, 2, 0, 0), body), 16);
    }

    private void StartScan()
    {
        if (_scanning) return;
        _scanning = true;
        _elapsed = 0;
        _shown = 0;
        _list.Children.Clear();
        _listCard.Visibility = Visibility.Collapsed;
        _scan.IsEnabled = false;
        _scan.Content = "Scanning…";
        _centre.Glyph = "";
        _centre.Foreground = Ui.B(Pal.Text);
        _title.Text = "Looking for devices…";
        _text.Text = "Checking USB, wireless receivers and the inside of this PC.";
        _sweepArc.Opacity = 1;
        _progress.Root.Visibility = Visibility.Visible;
    }

    private void ShowDone(bool animate)
    {
        _scanning = false;
        _scannedOnce = true;
        _scan.IsEnabled = true;
        _scan.Content = "Scan again";
        _centre.Glyph = "";
        _centre.Foreground = Ui.B(Pal.Good);
        _title.Text = $"Found {Devices.Length} devices";
        _text.Text = "All of them are set up and ready to use.";
        _sweepArc.Opacity = 0;
        _pulse.Opacity = 0;
        _progress.Root.Visibility = Visibility.Collapsed;
        while (_shown < Devices.Length) AddRow(animate);
        ScrollToStart();
    }

    private void AddRow(bool animate)
    {
        var d = Devices[_shown++];
        if (_list.Children.Count > 0) _list.Children.Add(Ui.Divider());
        var text = Ui.V(1, Ui.T(d.Name), Ui.T(d.Model, 12, Pal.Text2));
        text.VerticalAlignment = VerticalAlignment.Center;
        var ready = Ui.H(8, Ui.Icon("", 12, Pal.Good), Ui.T("Ready", 13, Pal.Text2));
        var g = Ui.G("A,*,150,90,A", 14, Ui.Plate(d.Glyph), text, Ui.Connected(d.Link), ready, Ui.Icon("", 12, Pal.Text3));
        var row = new Border { Child = g, Padding = new Thickness(16, 10, 20, 10) };
        Ui.Clickable(row, () => Window.Navigate(d.Tag));
        _list.Children.Add(row);
        _listCard.Visibility = Visibility.Visible;
        if (animate) Ui.Enter(row, 6);
    }

    private void Tick(double t, double dt)
    {
        if (!_scanning) return;
        _elapsed += dt;
        _sweep.Angle = (_sweep.Angle + dt * 300) % 360;
        double phase = _elapsed % 1.2 / 1.2;
        _pulseScale.ScaleX = _pulseScale.ScaleY = 0.35 + 0.65 * phase;
        _pulse.Opacity = 0.5 * (1 - phase);
        _progress.Fill.Width = 220 * Math.Min(1, _elapsed / ScanSeconds);

        // Devices appear one by one while the scan runs.
        int due = Math.Min(Devices.Length, (int)((_elapsed - 0.5) / 0.48) + 1);
        if (_elapsed > 0.5)
        {
            while (_shown < due) AddRow(animate: true);
            _title.Text = _shown == 1 ? "Found 1 device so far…" : $"Found {_shown} devices so far…";
        }
        if (_elapsed >= ScanSeconds) ShowDone(animate: true);
    }
}
