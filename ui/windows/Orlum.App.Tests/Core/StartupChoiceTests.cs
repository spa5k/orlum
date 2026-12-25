// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Services;

namespace Orlum.App.Tests.Core;

public sealed class StartupChoiceTests
{
    [Theory]
    [InlineData(null, false, false, true)] // first start
    [InlineData(true, true, false, true)] // installed again after an uninstall removed the entry
    [InlineData(false, true, false, false)] // switched off in Settings
    [InlineData(false, true, true, false)]
    [InlineData(null, true, true, true)] // settings from 0.1.0, on
    [InlineData(null, true, false, false)] // settings from 0.1.0, off
    public void OnUnlessThePersonSwitchedItOff(bool? saved, bool decidedBefore, bool entryPresent, bool wanted) =>
        Assert.Equal(wanted, StartupChoice.Wanted(saved, decidedBefore, entryPresent));
}
