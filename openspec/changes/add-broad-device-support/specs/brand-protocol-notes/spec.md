# Spec Delta

## Purpose

Keeps what was learned about each brand's devices and protocols in the repository, with enough
provenance to decide what may be ported and what must be reimplemented.

## ADDED Requirements

### Requirement: One note per analysed brand
`docs/protocols/<brand>.md` SHALL exist for each analysed brand, with these sections: summary,
sources, device table, protocol families, vendor software, confidence and implementation
recommendation.

#### Scenario: Note layout
- **WHEN** a reader opens a brand note
- **THEN** it has a device table with name, kind, VID:PID, transport and protocol family, and a confidence table

### Requirement: Sources carry licence tags
The sources section of a brand note SHALL give the licence of every open-source file relied on.
For OpenRGB files it SHALL give each file's SPDX tag (`GPL-2.0-or-later`, `GPL-2.0-only` or
`untagged`), because only the first may be ported.

#### Scenario: OpenRGB source
- **WHEN** a note relies on an OpenRGB controller file
- **THEN** the note lists that file with its SPDX tag

### Requirement: Brand notes are indexed
`docs/protocols/README.md` SHALL describe brand notes next to the per-device notes it already
describes, SHALL list them, and SHALL say they are research notes that are unverified on
hardware.

#### Scenario: Brand index
- **WHEN** a reader opens `docs/protocols/README.md`
- **THEN** it lists the brand notes and says they are unverified research

### Requirement: Clean-room rules
Brand notes SHALL contain facts only: ids, offsets, lengths, values and sequences. They SHALL
NOT contain vendor code, decompiled or disassembled output, vendor string tables, firmware, or
text copied from `GPL-2.0-only` or untagged OpenRGB files. Vendor installers and anything
extracted from them SHALL stay outside the repository.

#### Scenario: Repository check
- **WHEN** the repository is searched after this change
- **THEN** it contains no vendor binary and no file under `docs/protocols/` with pasted source code from a vendor
