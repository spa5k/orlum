# Design

## Context

`redesign-windows-ui` built the pages and their data flow. This change keeps the data flow (store, property store,
descriptor-driven controls, navigation by `NavRequest`) and replaces the layout and wording.

## Decisions

- **D1: Use the toolkit's cards instead of drawing our own.** `SettingsRow` and `SettingsExpanderRow` derive from
  `SettingsCard` and `SettingsExpander`, so sizes, states and wrapping match Windows. Both types are named in
  `Styles/Controls.xaml`, because WinUI cannot style or navigate to a type no XAML mentions. They must not hide a
  toolkit property with `new`: the XAML compiler then drops the base property from its type table and templates fail.
- **D2: Follow the Windows accent colour.** No fixed accent. The user's choice already has contrast-checked shades.
- **D3: One panel class per device kind.** `DevicePage` owns the title, header facts and "About this device";
  `IDevicePanel` builds everything between. Kinds that share a page: memory sticks.
- **D4: One lighting editor.** `LightingEditor` is the only place that shows on/off, brightness, effect and effect
  settings. Pages add entries ("Paint each key") instead of building another editor.
- **D5: The app's own words for known effects and settings** (`EffectWords`); the service's labels only for unknown ones.
- **D6: One name per device** (`DeviceWording.FriendlyName`): the product name when the exact model is known.

## Risks

- The toolkit's `SettingsCard` peer offers Invoke without implementing it, so `SettingsRow` has its own peer.
