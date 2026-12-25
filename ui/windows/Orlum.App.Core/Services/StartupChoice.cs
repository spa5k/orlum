// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
namespace Orlum.App.Services;

/// <summary>Whether the installed app should start with Windows.</summary>
public static class StartupChoice
{
    /// <summary>
    /// On, unless the person switched it off. An uninstall removes the startup entry but keeps the settings, so a
    /// missing entry only means "off" for settings from 0.1.0, which did not record the choice itself.
    /// </summary>
    /// <param name="saved">The recorded choice, if there is one.</param>
    /// <param name="decidedBefore">0.1.0 already set the entry once.</param>
    /// <param name="entryPresent">Windows has a startup entry for Orlum now.</param>
    public static bool Wanted(bool? saved, bool decidedBefore, bool entryPresent) =>
        saved ?? (!decidedBefore || entryPresent);
}
