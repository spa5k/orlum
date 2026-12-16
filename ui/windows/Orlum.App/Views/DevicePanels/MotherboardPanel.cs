// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Services;
using Orlum.App.Views.Sections;

namespace Orlum.App.Views.DevicePanels;

/// <summary>A motherboard, cooler or fan controller: its light headers, then its fans and temperatures.</summary>
internal sealed class MotherboardPanel : DevicePanel
{
    public MotherboardPanel(DevicePanelContext context)
        : base(context)
    {
    }

    protected override bool Build(DevicePagePlan plan)
    {
        if (plan.Sections.Any(s => s.Kind == DeviceSectionKind.Lighting))
        {
            Context.AddLighting();
        }
        foreach (var section in plan.Sections.Where(s => s.Kind is not DeviceSectionKind.Lighting))
        {
            foreach (var built in PropertySections.Build(section, Device.Id, Kind, Context.Bindings))
            {
                Context.AddTo(Context.Sections, built);
            }
        }
        return true;
    }
}
