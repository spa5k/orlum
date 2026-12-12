// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Lightsmith.App.Models;
using Windows.Foundation;

namespace Lightsmith.App.Controls;

/// <summary>
/// Geometry of the catalog's zone layouts (docs/assets.md "Zone layouts"): where each light of a zone goes, in the
/// 0..1 hero box. Pure functions, no XAML.
/// </summary>
public static class DeviceArtLayout
{
    /// <summary>
    /// Positions of <paramref name="count"/> lights for a <c>points</c> or <c>path</c> layout. <c>points</c> with
    /// exactly one position per light uses them as is; otherwise the lights are spread evenly along the polyline
    /// through the listed points (closed paths include the closing segment). Empty for <c>area</c> layouts.
    /// </summary>
    public static IReadOnlyList<Point> LedPositions(CatalogLayout layout, int count)
    {
        if (count <= 0)
        {
            return [];
        }
        switch (layout.Type)
        {
            case "points" when layout.Leds is { Count: > 0 } leds:
                if (leds.Count == count)
                {
                    return leds.Select(ToPoint).ToList();
                }
                return Spread(leds.Select(ToPoint).ToList(), closed: false, count);
            case "path" when layout.Points is { Count: > 0 } pts:
                return Spread(pts.Select(ToPoint).ToList(), layout.Closed, count);
            default:
                return [];
        }
    }

    /// <summary>The <c>area</c> rectangle (x, y, w, h in 0..1), or null for other layouts.</summary>
    public static Rect? Area(CatalogLayout layout) =>
        layout.Type == "area" && layout.Rect is { Length: 4 } r
            ? new Rect(Clamp(r[0]), Clamp(r[1]), Math.Max(0, Math.Min(r[2], 1 - Clamp(r[0]))), Math.Max(0, Math.Min(r[3], 1 - Clamp(r[1]))))
            : null;

    /// <summary>Distance between neighbouring lights for the layout (0..1 units), for sizing the dots.</summary>
    public static double Pitch(IReadOnlyList<Point> points, double aspect)
    {
        if (points.Count < 2)
        {
            return 0.05;
        }
        double sum = 0;
        for (var i = 1; i < points.Count; i++)
        {
            var dx = (points[i].X - points[i - 1].X) * aspect;
            var dy = points[i].Y - points[i - 1].Y;
            sum += Math.Sqrt(dx * dx + dy * dy);
        }
        return sum / (points.Count - 1);
    }

    /// <summary>Spread <paramref name="count"/> points evenly along the polyline.</summary>
    public static IReadOnlyList<Point> Spread(IReadOnlyList<Point> poly, bool closed, int count)
    {
        if (poly.Count == 1)
        {
            return Enumerable.Repeat(poly[0], count).ToList();
        }
        var pts = closed ? poly.Append(poly[0]).ToList() : poly.ToList();
        var lengths = new double[pts.Count - 1];
        double total = 0;
        for (var i = 0; i < lengths.Length; i++)
        {
            lengths[i] = Dist(pts[i], pts[i + 1]);
            total += lengths[i];
        }
        if (total <= 0)
        {
            return Enumerable.Repeat(pts[0], count).ToList();
        }
        var result = new List<Point>(count);
        for (var n = 0; n < count; n++)
        {
            // Open: ends included. Closed: evenly around the loop, no duplicate at the seam.
            var t = closed ? n / (double)count : count == 1 ? 0.5 : n / (double)(count - 1);
            result.Add(At(pts, lengths, total, t * total));
        }
        return result;
    }

    private static Point At(List<Point> pts, double[] lengths, double total, double d)
    {
        d = Math.Clamp(d, 0, total);
        for (var i = 0; i < lengths.Length; i++)
        {
            if (d <= lengths[i] || i == lengths.Length - 1)
            {
                var f = lengths[i] > 0 ? Math.Clamp(d / lengths[i], 0, 1) : 0;
                return new Point(pts[i].X + (pts[i + 1].X - pts[i].X) * f, pts[i].Y + (pts[i + 1].Y - pts[i].Y) * f);
            }
            d -= lengths[i];
        }
        return pts[^1];
    }

    private static double Dist(Point a, Point b) => Math.Sqrt((a.X - b.X) * (a.X - b.X) + (a.Y - b.Y) * (a.Y - b.Y));

    private static Point ToPoint(double[] p) => p.Length >= 2 ? new Point(Clamp(p[0]), Clamp(p[1])) : new Point(0, 0);

    private static double Clamp(double v) => double.IsFinite(v) ? Math.Clamp(v, 0, 1) : 0;
}
