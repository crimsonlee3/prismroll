# Pictures of the plug-in menus (build 42's two bugs)

Traven, on build 42:

1. "the plugin menu doesn't scroll down all the way"
2. "the whole window disappears when I try to use the search bar"

The pictures come from the debug binary with the shot scenes the fixes added:

```sh
export PATH="$HOME/.cargo/bin:$PATH" \
  CARGO_HOME=/Users/travenlee/Documents/deepseek-harness/default-workspace/.cargo-home \
  CARGO_TARGET_DIR=/Users/travenlee/Documents/deepseek-harness/default-workspace/pw-delivery/target
PROWAVE_SHOT_SCENE=mixpickermenu      $CARGO_TARGET_DIR/debug/prowave --layout-shots /tmp/menu
PROWAVE_SHOT_SCENE=mixpickermenuend   $CARGO_TARGET_DIR/debug/prowave --layout-shots /tmp/menuend
PROWAVE_SHOT_SCENE=mixpickersearch    $CARGO_TARGET_DIR/debug/prowave --layout-shots /tmp/search
```

`mixpickermenu`/`mixpickermenuend`/`mixpickersearch` are the first mixer strips' Audio FX
insert menu, kept open by `MixerView::shot_menu`. The menu lists a stand-in catalog of 48
third-party plug-ins (`hosted_plugins::install_shot_catalog`) on top of whatever the machine has,
so the list is longer than the menu at every window size. `mixpickermenuend` asks the list to be
scrolled to its end (`plugin_picker::SHOT_SCROLL_TO_END`), which is what the wheel and the arrow
keys do; `mixpickersearch` has "a" typed into the search field.

| picture | what it shows |
| :--- | :--- |
| `fx-menu-open-1024x700.png` | the menu open at the report's size: search field at the top, the categories, LADSPA and the format submenus below the fold |
| `fx-menu-scrolled-to-end-1024x700.png` | the same list at its end: LADSPA Plug-ins, then the Audio Unit/CLAP/VST3 submenus — the rows the wheel and the arrow keys reach |
| `fx-menu-search-1024x700.png` | "a" typed: the menu is still open, the field kept the keyboard, and the list narrows live (stock effects then the installed Audio Units/VST3s) |
| `fx-menu-scrolled-to-end-1920x1080.png` | the same end of the list in a tall window |

Notes on what was inspected in the crops:

- the search field stays at the top of the menu and is not scrolled away; the rows scroll under it;
- the last rows of the list are reachable: the scrolled-to-end pictures put the Audio Unit, CLAP
  and VST3 submenus at the bottom of the menu, in view;
- the menu is whole on screen (its frame ends inside the window) instead of running off the
  bottom edge, which is what made build 42's tail unreachable.

The unit tests that go with these pictures are
`plugin_picker::tests::a_long_menu_list_scrolls_to_its_last_row` (wheel, last row clicked, at
1024x700 and 1920x1080), `plugin_picker::tests::the_arrow_keys_walk_the_list_to_its_last_row`
(keyboard), `plugin_picker::tests::clicking_the_search_field_keeps_the_menu_open_and_typing_narrows_the_list`
and `mixer::tests::the_instrument_menu_keeps_its_search_field_open_and_narrows_live`.
