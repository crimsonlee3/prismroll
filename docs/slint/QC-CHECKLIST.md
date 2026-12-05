# Pro Wave beta QC checklist

Kept by Claude for Traven. Every bug fixed during the Slint facelift is listed here with
what to check, so the pass before beta testing covers the whole family of "simple" bugs.
Items marked (auto) should get an automated test before beta.

## Input goes to the right place
- [ ] The mouse wheel only moves what is under the pointer and on top: turning a knob or Q in a
      plug-in window must not scroll the tracks, mixer, piano roll, library or inspector. (auto)
- [ ] Dragging a control (pan, fader, send, knob) never scrolls or moves its container (the
      mixer moved with pan before 0.5.14).
- [ ] Keyboard shortcuts reach the app when no text field has focus; typing in a text field
      (track name, search, tempo) never triggers shortcuts.
- [ ] Menus and popups close on a click outside; submenus open on hover.

## Windows fit and stay reachable
- [ ] The main window fits the screen at its default size and every top-bar button is visible
      at 1440 points wide (narrow windows hide secondary buttons, never the settings).
- [ ] Every plug-in window opens fully on screen and cannot be resized smaller than its
      content (third-party: Acustica case).
- [ ] No window or panel can grow larger than the screen (the old sends window did).
- [ ] The mixer and editors dock resizes from its top edge; strips scroll when short.
- [ ] Settings and every menu are reachable on macOS (menus are in the window).

## Controls do something
- [ ] Every visible button, knob and menu item does what it says, or is dimmed with a reason
      ("Coming: needs engine support"). (auto: per plug-in, every parameter has a control)
- [ ] The region and track inspector edit the selected region / track (Transpose etc. did
      nothing before 0.5.14).
- [ ] Track names can be changed by double-clicking the strip's name plate; long names show
      in full on hover.
- [ ] Bus (Aux) strips are marked and coloured; every strip shows its input and output.
- [ ] Third-party plug-ins process audio when separate-process and In-process (meters move,
      compression is heard); compare against Logic.

## State sticks
- [ ] Settings (look, audio device, buffer) survive a restart.
- [ ] Save, close, reopen: tracks, plug-ins and their settings, sends, automation come back.
- [ ] Undo / redo after each kind of edit (mixer, region, plug-in).

## Looks
- [ ] Switching looks changes the whole app at once (Slint and egui parts), no mixed colours.
- [ ] Pro Wave Classic is the original grey look; the others are the new design.

## Recording and playback (before beta)
- [ ] Record audio and MIDI, with count-in and cycle; punch in/out.
- [ ] Bounce / export; freeze and unfreeze.
- [ ] CPU use of real projects compared with Logic (DeepSeek engine work).

## Keys, mouse and editors (0.5.16)
- [ ] Cmd+A, Cmd+C/V/X, Cmd+Z, Cmd+↑/↓ transpose in the Piano Roll; FL Piano Roll keys.
- [ ] Option-drag copies a region; Cmd-click on an empty MIDI lane makes a region (Pencil).
- [ ] Double-click an empty MIDI lane: a one-bar region opens in the Piano Roll.
- [ ] Double-click a region / right-click › Open in Piano Roll opens the Editors dock.
- [ ] Piano Roll: ↔ cursor on both note edges; drag either edge; the middle moves the note.
- [ ] Piano Roll ruler: drag sets a loop range; Space over the Piano Roll loops the region
      (or the range), Space again stops and returns to its start (Settings can turn it off).
- [ ] Quick grab-and-pull drags work (dividers, faders, notes), no click landing elsewhere.
- [ ] File browser divider drags; long names readable when widened.
- [ ] Every top-bar button is there at 1440 wide (13-14" laptop).
- [ ] Slot menu: Disable Plug-in (unloaded, no CPU) and Enable; instrument menu too.
- [ ] Auto Gain: the A lights while it listens (~3 s of sound), then sets once; pressing
      again re-measures instead of stacking.
- [ ] Region right-click: Cut/Copy/Paste, Split, Join, Bounce in Place, Quantize, Transpose.
