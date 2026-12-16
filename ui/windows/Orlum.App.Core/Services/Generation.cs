// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
namespace Orlum.App.Services;

/// <summary>
/// A counter that tells overlapping loads apart: each load takes a ticket with <see cref="Next"/> before it starts and
/// applies its results only while <see cref="IsCurrent"/> still holds, so a slow, stale load can't overwrite the
/// results of a newer one. Single-threaded (UI thread) use.
/// </summary>
public sealed class Generation
{
    private long _current;

    /// <summary>Start a new load; every earlier ticket stops being current.</summary>
    public long Next() => ++_current;

    /// <summary>True while no newer load has started since <paramref name="ticket"/> was taken.</summary>
    public bool IsCurrent(long ticket) => ticket == _current;
}
