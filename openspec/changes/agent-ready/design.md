# Design

## D1. Skills ship inside the binary

`orlum skill install` writes files that are compiled in with `include_str!`. They match the
installed version, need no network, and work while the repository is private. The sources live in
`skills/<name>/SKILL.md`, the layout common skill installers expect, so they can also be
installed from the repository once it is public.

The two references of `orlum-add-device` are not copies: `docs/protocol-packs.md` and
`docs/agents/device-support.md` are embedded from where they are.

`install` needs `--agent` or `--dir`. Guessing an agent would write into a folder the user did not
name. A file that differs stops the command before the first write, because the user may have
edited it.

## D2. What the add-device skill may do

It keeps the rules of the device support playbook. Writing and checking a pack sends nothing, so
the agent may do it. Loading a pack or switching a driver on makes Orlum write to the device, so
the skill makes the agent show what will be sent and where the bytes come from, and leaves the
administrator step to the user.

## D3. Display names resolve in the engine

`profiles.load` takes a name first, then a display name that only one scene has, ignoring case.
Doing it in the engine gives the CLI, MCP and any other client the same behaviour. Only loading
does this: saving and deleting need the exact name, because a wrong match there loses data. An
impossible name that matches nothing stays `invalid_params`, as the state-persistence spec says,
with a hint that lists the scenes.

## D4. Test vectors at load

A user pack reaches a device through the LocalSystem service, so the loader runs the check that
`orlum dev pack check` runs. Packs that only read values have nothing to render and need no
vectors.
