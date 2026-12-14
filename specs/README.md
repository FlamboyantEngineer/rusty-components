# Specifications

Each file specifies one area. A requirement has an id, `RC-<AREA>-<n>.<m>`, which the code and
the tests that check it name. A behaviour change updates its requirement and its tests in the
same pull request.

| File | Area |
| --- | --- |
| [THEME.md](THEME.md) | Tokens from ui-components, egui styles, fonts |
| [GLYPHS.md](GLYPHS.md) | Built-in glyphs |
| [FOCUS.md](FOCUS.md) | Keyboard focus rings |
| [BUTTON.md](BUTTON.md) | Button, toggle button, button group |
| [TEXT.md](TEXT.md) | Link, badge, shortcut, separator |
| [CHOICE.md](CHOICE.md) | Checkbox, radio, switch, segmented choice, tabs |
| [TOOLTIP.md](TOOLTIP.md) | Tooltip |
| [MENU.md](MENU.md) | Menu rows, dropdown menu, context menu, menubar, select |
| [FIELD.md](FIELD.md) | Field layout, control frame, validation |
| [TEXT-FIELD.md](TEXT-FIELD.md) | Input, text field |
| [PROGRESS.md](PROGRESS.md) | Spinner, progress bar |
| [LAYOUT.md](LAYOUT.md) | Stack, cluster, grid, toolbar row, status bar |
| [SPLIT.md](SPLIT.md) | Resize handle, split view, fixed split |
| [DOCK-PANEL.md](DOCK-PANEL.md) | Dock panel |
| [LABS.md](LABS.md) | Labs and showcases |

Every widget follows the ui-components component of the same name: its spec there
(`specs/<NAME>.md`) and its reference partial (`labs/reference/<name>.css`) are the behaviour and
drawing reference. Where this library differs, its spec says so.
