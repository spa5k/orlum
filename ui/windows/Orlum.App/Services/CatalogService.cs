// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Diagnostics;
using System.Runtime.InteropServices.WindowsRuntime;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using Orlum.App.Models;
using Microsoft.Graphics.Canvas;
using Microsoft.Graphics.Canvas.Svg;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using Windows.Storage.Streams;

namespace Orlum.App.Services;

/// <summary>Where the catalog lives (catalog design D9). <see cref="Default"/> for the app; explicit paths for tools.</summary>
/// <param name="BuiltIn">The built-in catalog (<c>&lt;app dir&gt;\assets\devices\</c>), or null when none was found.</param>
/// <param name="PackRoots">Folders that hold packs, highest priority first (per user, then per machine).</param>
/// <param name="CacheDir">Raster cache, or null for memory only.</param>
public sealed record CatalogLocations(string? BuiltIn, IReadOnlyList<string> PackRoots, string? CacheDir)
{
    /// <summary>Environment variable that overrides the per-user data root (tests, dev instances).</summary>
    public const string HomeEnv = "ORLUM_HOME";

    /// <summary>
    /// The app's locations: the built-in catalog beside the app (or, in a development build, the repository's
    /// <c>assets/devices</c> found by walking up from the output folder); packs under
    /// <c>%LOCALAPPDATA%\Orlum\assets\packs</c> then <c>%ProgramData%\Orlum\assets\packs</c>; the cache under
    /// <c>%LOCALAPPDATA%\Orlum\cache\assets</c>. With <c>ORLUM_HOME</c> set, both pack roots collapse into
    /// <c>$ORLUM_HOME\assets\packs</c> and the cache moves to <c>$ORLUM_HOME\cache\assets</c>.
    /// </summary>
    public static CatalogLocations Default()
    {
        var home = Environment.GetEnvironmentVariable(HomeEnv);
        string userRoot, machineRoot;
        if (!string.IsNullOrWhiteSpace(home))
        {
            userRoot = machineRoot = home;
        }
        else
        {
            userRoot = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Orlum");
            machineRoot = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.CommonApplicationData), "Orlum");
        }
        var packRoots = new List<string> { Path.Combine(userRoot, "assets", "packs") };
        var machinePacks = Path.Combine(machineRoot, "assets", "packs");
        if (!packRoots.Contains(machinePacks, StringComparer.OrdinalIgnoreCase))
        {
            packRoots.Add(machinePacks);
        }
        return new CatalogLocations(FindBuiltIn(), packRoots, Path.Combine(userRoot, "cache", "assets"));
    }

    /// <summary><c>&lt;app dir&gt;\assets\devices</c>, else the nearest <c>assets\devices</c> above the app (a repo build).</summary>
    public static string? FindBuiltIn()
    {
        var beside = Path.Combine(AppContext.BaseDirectory, "assets", "devices");
        if (File.Exists(Path.Combine(beside, "catalog.index.json")))
        {
            return beside;
        }
        for (var dir = new DirectoryInfo(AppContext.BaseDirectory).Parent; dir is not null; dir = dir.Parent)
        {
            var candidate = Path.Combine(dir.FullName, "assets", "devices");
            if (File.Exists(Path.Combine(candidate, "catalog.index.json")))
            {
                return candidate;
            }
        }
        return null;
    }
}

/// <summary>Colours, scale and size for one rendered image.</summary>
/// <param name="Dark">Pick the <c>dark</c> variant when the entry has one.</param>
/// <param name="Palette">Colours for the theme tokens.</param>
public sealed record CatalogArtStyle(bool Dark, ArtPalette Palette);

/// <summary>
/// The device catalog for the app (catalog design D9, redesign D7): loads the index files of the built-in
/// catalog and the asset packs, resolves a live device to an entry exactly like <c>orlum dev catalog resolve</c>,
/// and rasterizes art (token-substituted SVG through Win2D, or the best PNG) with an in-memory LRU and a disk cache.
/// Nothing here throws for bad catalog data: broken packs are skipped and broken images fall back down the chain.
/// Use from the UI thread; rendering runs on the thread pool.
/// </summary>
public sealed class CatalogService : IDisposable
{
    private const string Categories = "categories";
    private const long MemoryBudgetBytes = 32L * 1024 * 1024;

    private readonly CatalogLocations _locations;
    private readonly SynchronizationContext? _context;
    private readonly List<FileSystemWatcher> _watchers = [];
    private readonly Lru _memory = new(MemoryBudgetBytes);
    private readonly Dictionary<string, (DateTime Stamp, long Length, string Hash)> _hashes = new(StringComparer.OrdinalIgnoreCase);
    private readonly Lock _hashLock = new();
    private Timer? _reloadTimer;
    private IReadOnlyList<CatalogRoot> _roots = [];

    private static CatalogService? _shared;

    /// <summary>The app-wide catalog (default locations), created on first use. Use it from the UI thread.</summary>
    public static CatalogService Shared => _shared ??= new CatalogService();

    public CatalogService(CatalogLocations? locations = null, bool watchPacks = true)
    {
        _locations = locations ?? CatalogLocations.Default();
        _context = SynchronizationContext.Current;
        Reload();
        if (watchPacks)
        {
            WatchPacks();
        }
    }

    /// <summary>Raised (on the creating thread) after the indexes were re-read because a pack folder changed.</summary>
    public event EventHandler? CatalogChanged;

    public CatalogLocations Locations => _locations;

    /// <summary>The roots in priority order (packs first, built-in last).</summary>
    public IReadOnlyList<CatalogRoot> Roots => _roots;

    /// <summary>Problems met while loading (skipped packs, unreadable indexes), for the dev page and logs.</summary>
    public IReadOnlyList<string> LoadProblems { get; private set; } = [];

    /// <summary>When false, SVGs are never rasterized (Win2D unavailable): only PNG variants are used.</summary>
    public bool SvgEnabled { get; set; } = true;

    /// <summary>Re-read every index (packs and built-in).</summary>
    public void Reload()
    {
        var problems = new List<string>();
        var roots = new List<CatalogRoot>();
        foreach (var packRoot in _locations.PackRoots)
        {
            if (!Directory.Exists(packRoot))
            {
                continue;
            }
            var packs = new List<CatalogRoot>();
            IEnumerable<string> dirs;
            try
            {
                dirs = Directory.EnumerateDirectories(packRoot).ToList();
            }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException)
            {
                problems.Add($"{packRoot}: {e.Message}");
                continue;
            }
            foreach (var dir in dirs)
            {
                if (CatalogRoot.TryLoad(dir, isPack: true, out var root, out var why))
                {
                    packs.Add(root!);
                }
                else
                {
                    problems.Add($"skipped pack {dir}: {why}");
                }
            }
            // Within one root, packs are ordered by id.
            roots.AddRange(packs.OrderBy(p => p.PackId, StringComparer.Ordinal));
        }
        if (_locations.BuiltIn is { } builtIn)
        {
            if (CatalogRoot.TryLoad(builtIn, isPack: false, out var root, out var why))
            {
                roots.Add(root!);
            }
            else
            {
                problems.Add($"built-in catalog {builtIn}: {why}");
            }
        }
        else
        {
            problems.Add("no built-in catalog found beside the app");
        }
        foreach (var p in problems)
        {
            Debug.WriteLine($"[catalog] {p}");
        }
        _roots = roots;
        LoadProblems = problems;
    }

    /// <summary>
    /// Resolve a device (catalog design D4): (1) bus+vid+pid+model, (2) bus+vid+pid without model — across roots,
    /// specificity first, then root priority; then the chain entry → inherited → <c>categories/&lt;kind&gt;</c> →
    /// <c>categories/other</c>. Same inputs, same result as <c>orlum dev catalog resolve</c>.
    /// </summary>
    public CatalogDevice Resolve(CatalogQuery q)
    {
        var roots = _roots;
        var vid = q.Vid.Trim().ToLowerInvariant();
        var pid = q.Pid.Trim().ToLowerInvariant();
        var model = q.Model?.Trim().ToLowerInvariant() is { Length: > 0 } m ? m : null;
        var hexOk = IsHex4(vid) && IsHex4(pid);

        (int Root, string Id, CatalogMatchKind Level)? chosen = null;
        if (hexOk)
        {
            foreach (var (level, withModel) in new[] { (CatalogMatchKind.Model, true), (CatalogMatchKind.VidPid, false) })
            {
                if (withModel && model is null)
                {
                    continue;
                }
                for (var ri = 0; ri < roots.Count && chosen is null; ri++)
                {
                    foreach (var mk in roots[ri].Index.Matches)
                    {
                        var hit = mk.Bus == q.Bus
                            && string.Equals(mk.Vid, vid, StringComparison.OrdinalIgnoreCase)
                            && string.Equals(mk.Pid, pid, StringComparison.OrdinalIgnoreCase)
                            && (withModel
                                ? mk.Model is { } mm && string.Equals(mm.Trim(), model, StringComparison.OrdinalIgnoreCase)
                                : mk.Model is null);
                        if (hit && roots[ri].Get(mk.Entry) is not null)
                        {
                            chosen = (ri, mk.Entry, level);
                            break;
                        }
                    }
                }
                if (chosen is not null)
                {
                    break;
                }
            }
        }

        int? Find(string id)
        {
            for (var i = 0; i < roots.Count; i++)
            {
                if (roots[i].Get(id) is not null)
                {
                    return i;
                }
            }
            return null;
        }

        var chain = new List<CatalogChainStep>();
        void Push(int ri, string id, string reason)
        {
            if (chain.Any(s => s.Entry.Id == id) || roots[ri].Get(id) is not { } e)
            {
                return;
            }
            chain.Add(new CatalogChainStep(e, roots[ri].EntryDir(id), roots[ri].Dir, reason));
        }

        var categoryKind = q.Kind is { Length: > 0 } k ? k : null;
        if (chosen is { } c)
        {
            Push(c.Root, c.Id, "entry");
            var e = roots[c.Root].Get(c.Id)!;
            if (e.Inherits is { } t && Find(t) is { } ti)
            {
                Push(ti, t, "inherits");
            }
            // The daemon's kind wins; the entry's kind is used when the daemon has none.
            categoryKind ??= e.Kind;
        }
        if (categoryKind is not null && Find($"{Categories}/{categoryKind}") is { } ci)
        {
            Push(ci, $"{Categories}/{categoryKind}", "category");
        }
        var other = $"{Categories}/other";
        if (Find(other) is { } oi)
        {
            Push(oi, other, "other");
        }

        var matchedBy = chosen?.Level
            ?? (chain.Count > 0 && chain[0].Reason == "category" ? CatalogMatchKind.Kind : CatalogMatchKind.Other);
        return new CatalogDevice(matchedBy, chain);
    }

    /// <summary>Resolve from a device id (<c>bus:vid:pid:…</c>), its <c>model</c> and kind.</summary>
    public CatalogDevice ResolveDevice(string deviceId, string? model, string? kind) =>
        Resolve(CatalogQuery.FromDeviceId(deviceId, model, kind));

    /// <summary>
    /// Put a generic shape entry (<c>shapes/&lt;kind&gt;-&lt;shape&gt;</c>, e.g. <c>shapes/mouse-mmo</c>) in front of the
    /// category art of a device whose picture would otherwise come from its category, so it gets art for its type
    /// (chosen by the app from what the device reports). A product entry without a picture of its own (name only) keeps
    /// its name and facts and gets the shape's picture, callouts and zones; a device with its own picture keeps it; an
    /// unknown shape id changes nothing.
    /// </summary>
    public CatalogDevice WithShape(CatalogDevice resolved, string? shapeId)
    {
        if (shapeId is null || resolved.Chain.Any(s => s.Entry.Id == shapeId))
        {
            return resolved;
        }
        var art = resolved.ImageSet(CatalogImageRole.Hero)?.Step;
        var at = art is null ? resolved.Chain.Count : resolved.Chain.ToList().IndexOf(art);
        if (art is not null && art.Reason is not ("category" or "other") && !art.Entry.Id.StartsWith("categories/", StringComparison.Ordinal))
        {
            return resolved; // the device's own picture
        }
        var roots = _roots;
        for (var i = 0; i < roots.Count; i++)
        {
            if (roots[i].Get(shapeId) is { } e)
            {
                var step = new CatalogChainStep(e, roots[i].EntryDir(shapeId), roots[i].Dir, "shape");
                var chain = resolved.Chain.ToList();
                chain.Insert(at, step);
                return new CatalogDevice(resolved.MatchedBy, chain);
            }
        }
        return resolved;
    }

    /// <summary>The category entry for a kind (for kind pages and the dev page), falling back to <c>other</c>.</summary>
    public CatalogDevice ResolveKind(string kind) => Resolve(new CatalogQuery("", "", "", null, kind));

    /// <summary>Every kind that has a category in the built-in catalog, in index order.</summary>
    public IReadOnlyList<string> CategoryKinds() =>
        _roots.LastOrDefault(r => !r.IsPack)?.Index.Categories.Keys.ToList() ?? [];

    /// <summary>
    /// The image for <paramref name="role"/> at <paramref name="heightDip"/> × <paramref name="scale"/> pixels, walking
    /// the fallback chain past missing, unreadable or out-of-subset files. Null when no step has a usable image.
    /// Must be called on the UI thread (it creates the <see cref="ImageSource"/>).
    /// </summary>
    public async Task<ImageSource?> GetImageAsync(CatalogDevice device, CatalogImageRole role, CatalogArtStyle style,
        double heightDip, double scale, CancellationToken ct = default)
    {
        var bytes = await GetImageBytesAsync(device, role, style, heightDip, scale, ct);
        if (bytes is null || ct.IsCancellationRequested)
        {
            return null;
        }
        var bitmap = new BitmapImage();
        using var stream = new InMemoryRandomAccessStream();
        await stream.WriteAsync(bytes.AsBuffer());
        stream.Seek(0);
        await bitmap.SetSourceAsync(stream);
        return bitmap;
    }

    /// <summary>The PNG bytes behind <see cref="GetImageAsync"/> (thread-agnostic), with the source that was used.</summary>
    public Task<byte[]?> GetImageBytesAsync(CatalogDevice device, CatalogImageRole role, CatalogArtStyle style,
        double heightDip, double scale, CancellationToken ct = default) =>
        Task.Run(() => RenderChain(device, role, style, heightDip, scale, ct), ct);

    private async Task<byte[]?> RenderChain(CatalogDevice device, CatalogImageRole role, CatalogArtStyle style,
        double heightDip, double scale, CancellationToken ct)
    {
        scale = Math.Clamp(scale, 0.5, 8);
        foreach (var step in device.Chain)
        {
            ct.ThrowIfCancellationRequested();
            var set = device.ImagesOf(step, role);
            if (set is null)
            {
                continue;
            }
            var (variant, variantName) = style.Dark && set.Dark is not null ? (set.Dark, "dark") : (set.Light, "light");
            if (variant is null)
            {
                continue;
            }
            var hPx = Math.Clamp((int)Math.Round(heightDip * scale), 8, 4096);
            var wPx = Math.Clamp((int)Math.Round(hPx * set.Aspect), 8, 4096);
            if (variant.Svg is { } svg && SvgEnabled)
            {
                var result = await TryRenderSvg(step, role, set, variantName, svg, style.Palette, wPx, hPx);
                if (result is not null)
                {
                    return result;
                }
            }
            if (variant.Png is { Count: > 0 } pngs && TryReadPng(step, set, pngs, scale) is { } png)
            {
                return png;
            }
        }
        return null;
    }

    private async Task<byte[]?> TryRenderSvg(CatalogChainStep step, CatalogImageRole role, CatalogImageSet set,
        string variantName, string file, ArtPalette palette, int wPx, int hPx)
    {
        if (ResolveFile(step, file) is not { } path)
        {
            return null;
        }
        try
        {
            var info = new FileInfo(path);
            if (!info.Exists || info.Length > CatalogSvg.MaxSvgBytes)
            {
                return null;
            }
            var hash = SourceHash(path, info);
            var paletteKey = set.ThemeTint ? palette.Key : "asis";
            var key = $"{step.Root}|{step.Entry.Id}|{role}|{variantName}|{wPx}x{hPx}|{paletteKey}|{hash}";
            if (_memory.Get(key) is { } cached)
            {
                return cached;
            }
            var diskPath = DiskPath(key);
            if (diskPath is not null && File.Exists(diskPath))
            {
                try
                {
                    var fromDisk = await File.ReadAllBytesAsync(diskPath);
                    if (fromDisk.Length > 8 && CatalogSvg.CheckPng(fromDisk, 0) is null)
                    {
                        _memory.Put(key, fromDisk);
                        return fromDisk;
                    }
                }
                catch (IOException)
                {
                    // Re-render below.
                }
            }

            var text = await File.ReadAllTextAsync(path);
            if (CatalogSvg.Check(text, set.ThemeTint, set.Aspect) is { } problem)
            {
                Debug.WriteLine($"[catalog] {step.Entry.Id}/{file}: not rendered: {problem}");
                return null;
            }
            if (set.ThemeTint)
            {
                text = CatalogSvg.ApplyPalette(text, palette);
            }
            var png = await RasterizeSvg(text, wPx, hPx);
            _memory.Put(key, png);
            if (diskPath is not null)
            {
                WriteCache(diskPath, png);
            }
            return png;
        }
        catch (Exception e) when (e is not OperationCanceledException)
        {
            Debug.WriteLine($"[catalog] {step.Entry.Id}/{file}: {e.Message}");
            return null;
        }
    }

    /// <summary>Rasterize an SVG document to PNG bytes with Win2D (the viewBox is fitted into w × h, centred).</summary>
    public static async Task<byte[]> RasterizeSvg(string svgText, int wPx, int hPx)
    {
        for (var attempt = 0; ; attempt++)
        {
            var device = CanvasDevice.GetSharedDevice();
            try
            {
                using var doc = CanvasSvgDocument.LoadFromXml(device, svgText);
                using var target = new CanvasRenderTarget(device, wPx, hPx, 96);
                using (var ds = target.CreateDrawingSession())
                {
                    ds.Clear(Microsoft.UI.Colors.Transparent);
                    ds.DrawSvg(doc, new Windows.Foundation.Size(wPx, hPx));
                }
                using var stream = new InMemoryRandomAccessStream();
                await target.SaveAsync(stream, CanvasBitmapFileFormat.Png);
                var bytes = new byte[stream.Size];
                stream.Seek(0);
                using var reader = new DataReader(stream);
                await reader.LoadAsync((uint)stream.Size);
                reader.ReadBytes(bytes);
                return bytes;
            }
            catch (Exception e) when (attempt == 0 && device.IsDeviceLost(e.HResult))
            {
                device.RaiseDeviceLost();
            }
        }
    }

    private byte[]? TryReadPng(CatalogChainStep step, CatalogImageSet set, Dictionary<string, string> pngs, double scale)
    {
        // The smallest PNG at or above the display scale, else the largest.
        var options = pngs
            .Select(kv => (Scale: kv.Key.TrimEnd('x', 'X') is var n && double.TryParse(n, System.Globalization.CultureInfo.InvariantCulture, out var s) ? s : 0, File: kv.Value))
            .Where(o => o.Scale > 0)
            .OrderBy(o => o.Scale)
            .ToList();
        var ordered = options.Where(o => o.Scale >= scale - 0.01).Concat(options.Where(o => o.Scale < scale - 0.01).Reverse());
        foreach (var (_, file) in ordered)
        {
            if (ResolveFile(step, file) is not { } path)
            {
                continue;
            }
            try
            {
                var info = new FileInfo(path);
                if (!info.Exists || info.Length > CatalogSvg.MaxPngBytes)
                {
                    continue;
                }
                var key = $"png|{path}|{SourceHash(path, info)}";
                if (_memory.Get(key) is { } cached)
                {
                    return cached;
                }
                var bytes = File.ReadAllBytes(path);
                if (CatalogSvg.CheckPng(bytes, set.Aspect) is { } problem)
                {
                    Debug.WriteLine($"[catalog] {step.Entry.Id}/{file}: not shown: {problem}");
                    continue;
                }
                _memory.Put(key, bytes);
                return bytes;
            }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException)
            {
                Debug.WriteLine($"[catalog] {step.Entry.Id}/{file}: {e.Message}");
            }
        }
        return null;
    }

    /// <summary>A file referenced by an entry, only if it stays inside the entry folder.</summary>
    private static string? ResolveFile(CatalogChainStep step, string file)
    {
        if (file.Contains("..", StringComparison.Ordinal) || Path.IsPathRooted(file) || file.Contains(':', StringComparison.Ordinal))
        {
            return null;
        }
        var path = Path.GetFullPath(Path.Combine(step.EntryDir, file));
        var dir = Path.GetFullPath(step.EntryDir).TrimEnd(Path.DirectorySeparatorChar) + Path.DirectorySeparatorChar;
        return path.StartsWith(dir, StringComparison.OrdinalIgnoreCase) ? path : null;
    }

    private string SourceHash(string path, FileInfo info)
    {
        lock (_hashLock)
        {
            if (_hashes.TryGetValue(path, out var h) && h.Stamp == info.LastWriteTimeUtc && h.Length == info.Length)
            {
                return h.Hash;
            }
        }
        var hash = Convert.ToHexString(SHA256.HashData(File.ReadAllBytes(path)))[..16].ToLowerInvariant();
        lock (_hashLock)
        {
            _hashes[path] = (info.LastWriteTimeUtc, info.Length, hash);
        }
        return hash;
    }

    private string? DiskPath(string key) =>
        _locations.CacheDir is { } dir
            ? Path.Combine(dir, Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(key)))[..32].ToLowerInvariant() + ".png")
            : null;

    private static void WriteCache(string path, byte[] png)
    {
        try
        {
            Directory.CreateDirectory(Path.GetDirectoryName(path)!);
            var tmp = path + "." + Environment.ProcessId + ".tmp";
            File.WriteAllBytes(tmp, png);
            File.Move(tmp, path, overwrite: true);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            // The cache is optional; it can be deleted at any time.
            Debug.WriteLine($"[catalog] cache write failed: {e.Message}");
        }
    }

    /// <summary>Forget rendered images held in memory (the disk cache stays).</summary>
    public void ClearMemoryCache() => _memory.Clear();

    private void WatchPacks()
    {
        foreach (var root in _locations.PackRoots)
        {
            try
            {
                if (!Directory.Exists(root))
                {
                    continue;
                }
                var w = new FileSystemWatcher(root)
                {
                    IncludeSubdirectories = true,
                    NotifyFilter = NotifyFilters.FileName | NotifyFilters.DirectoryName | NotifyFilters.LastWrite,
                };
                w.Changed += OnPackChanged;
                w.Created += OnPackChanged;
                w.Deleted += OnPackChanged;
                w.Renamed += OnPackChanged;
                w.EnableRaisingEvents = true;
                _watchers.Add(w);
            }
            catch (Exception e) when (e is IOException or ArgumentException or UnauthorizedAccessException)
            {
                Debug.WriteLine($"[catalog] cannot watch {root}: {e.Message}");
            }
        }
    }

    private void OnPackChanged(object sender, FileSystemEventArgs e)
    {
        // Debounce: a pack copy raises many events.
        _reloadTimer?.Dispose();
        _reloadTimer = new Timer(_ =>
        {
            void Run()
            {
                Reload();
                _memory.Clear();
                CatalogChanged?.Invoke(this, EventArgs.Empty);
            }
            if (_context is not null)
            {
                _context.Post(_ => Run(), null);
            }
            else
            {
                Run();
            }
        }, null, 500, Timeout.Infinite);
    }

    private static bool IsHex4(string s) => s.Length == 4 && s.All(Uri.IsHexDigit);

    public void Dispose()
    {
        foreach (var w in _watchers)
        {
            w.Dispose();
        }
        _watchers.Clear();
        _reloadTimer?.Dispose();
    }

    /// <summary>A small byte-budgeted LRU of PNG bytes.</summary>
    private sealed class Lru(long budget)
    {
        private readonly LinkedList<(string Key, byte[] Value)> _order = new();
        private readonly Dictionary<string, LinkedListNode<(string Key, byte[] Value)>> _map = [];
        private readonly Lock _lock = new();
        private long _bytes;

        public byte[]? Get(string key)
        {
            lock (_lock)
            {
                if (!_map.TryGetValue(key, out var node))
                {
                    return null;
                }
                _order.Remove(node);
                _order.AddFirst(node);
                return node.Value.Value;
            }
        }

        public void Put(string key, byte[] value)
        {
            lock (_lock)
            {
                if (_map.Remove(key, out var old))
                {
                    _order.Remove(old);
                    _bytes -= old.Value.Value.Length;
                }
                _map[key] = _order.AddFirst((key, value));
                _bytes += value.Length;
                while (_bytes > budget && _order.Last is { } last && last != _order.First)
                {
                    _order.RemoveLast();
                    _map.Remove(last.Value.Key);
                    _bytes -= last.Value.Value.Length;
                }
            }
        }

        public void Clear()
        {
            lock (_lock)
            {
                _order.Clear();
                _map.Clear();
                _bytes = 0;
            }
        }
    }
}

/// <summary>One catalog folder (a pack or the built-in catalog) with its index and lazily read entries.</summary>
public sealed class CatalogRoot
{
    private const int MaxIndexBytes = 4 * 1024 * 1024;
    private const int MaxEntryBytes = 256 * 1024;

    private readonly Dictionary<string, CatalogIndexEntry> _byId;
    private readonly Dictionary<string, CatalogEntry?> _entries = new(StringComparer.Ordinal);
    private readonly Lock _lock = new();

    private CatalogRoot(string dir, CatalogIndex index, CatalogPackInfo? pack)
    {
        Dir = dir;
        Index = index;
        Pack = pack;
        _byId = index.Entries
            .GroupBy(e => e.Id, StringComparer.Ordinal)
            .ToDictionary(g => g.Key, g => g.First(), StringComparer.Ordinal);
    }

    public string Dir { get; }
    public CatalogIndex Index { get; }
    public CatalogPackInfo? Pack { get; }
    public bool IsPack => Pack is not null;
    public string PackId => Pack?.Id ?? "";

    /// <summary>Read <c>catalog.index.json</c> (and <c>pack.json</c> for a pack). False with a reason on any problem.</summary>
    public static bool TryLoad(string dir, bool isPack, out CatalogRoot? root, out string? why)
    {
        root = null;
        try
        {
            CatalogPackInfo? pack = null;
            if (isPack)
            {
                pack = ReadJson<CatalogPackInfo>(Path.Combine(dir, "pack.json"), 64 * 1024);
                if (pack is null || pack.Schema != 1 || string.IsNullOrWhiteSpace(pack.Id))
                {
                    why = "pack.json is missing or invalid";
                    return false;
                }
            }
            var index = ReadJson<CatalogIndex>(Path.Combine(dir, "catalog.index.json"), MaxIndexBytes);
            if (index is null || index.Schema != 1)
            {
                why = "catalog.index.json is missing or not schema 1";
                return false;
            }
            root = new CatalogRoot(dir, index, pack);
            why = null;
            return true;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or JsonException or NotSupportedException)
        {
            why = e.Message;
            return false;
        }
    }

    /// <summary>The entry's folder.</summary>
    public string EntryDir(string id) =>
        _byId.TryGetValue(id, out var ie) && Path.GetDirectoryName(ie.Path) is { Length: > 0 } d
            ? Path.Combine(Dir, d)
            : Path.Combine(Dir, id);

    /// <summary>The entry's <c>device.json</c>, read once; null when the index does not list it or it cannot be read.</summary>
    public CatalogEntry? Get(string id)
    {
        if (!_byId.TryGetValue(id, out var ie))
        {
            return null;
        }
        lock (_lock)
        {
            if (_entries.TryGetValue(id, out var cached))
            {
                return cached;
            }
        }
        CatalogEntry? entry = null;
        try
        {
            if (!ie.Path.Contains("..", StringComparison.Ordinal) && !Path.IsPathRooted(ie.Path))
            {
                entry = ReadJson<CatalogEntry>(Path.Combine(Dir, ie.Path), MaxEntryBytes);
                if (entry is not null && (entry.Schema != 1 || entry.Id != id))
                {
                    Debug.WriteLine($"[catalog] {Dir}: {ie.Path} does not describe {id}");
                    entry = null;
                }
            }
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or JsonException or NotSupportedException)
        {
            Debug.WriteLine($"[catalog] {Dir}: {ie.Path}: {e.Message}");
        }
        lock (_lock)
        {
            _entries[id] = entry;
        }
        return entry;
    }

    private static T? ReadJson<T>(string path, int maxBytes)
    {
        var info = new FileInfo(path);
        if (!info.Exists || info.Length > maxBytes)
        {
            return default;
        }
        using var stream = File.OpenRead(path);
        return JsonSerializer.Deserialize<T>(stream, CatalogJson.Options);
    }
}
