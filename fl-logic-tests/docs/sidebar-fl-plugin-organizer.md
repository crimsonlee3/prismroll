# Parked project: FL Studio plugin organizer

**Status: recorded for a separate project; not implemented or run.** The immediate priority remains reliable FL-to-Logic conversion. This tool should remove the repetitive work of creating manufacturer folders and adding newly scanned plugins to FL Studio's usable database.

## Files and workflow

The extension Traven was recalling is **`.fst`**: the FL preset/database entry used to load a plugin. FL's generated **`.nfo`** metadata can contain the vendor name. Existing database entries may also have thumbnail companions; preserve those when present rather than treating them as disposable files. The actual VST/AU/CLAP binaries are separate and must stay in their installed locations. [1] [2]

FL Studio already offers a verified plugin scan that separates **Effects** from **Generators**. Newly scanned plugins appear under `Plugin database > Installed`, including `New` and format-specific folders. Favorites used in normal add-plugin menus live in the Effects/Generators database folders above Installed. Those categories are ordinary filesystem folders that FL explicitly allows users to reorganize. This is the distinction the tool should address; a verified scan alone is not a guarantee that the user's favorites get manufacturer folders automatically. [1]

## Reuse an existing implementation

There is already a relevant MIT-licensed Python project: **demberto/FL-PluginDB-Organiser**. It reads FL `.nfo` files, groups entries by vendor, and produces Effects/Generators folders on Windows or macOS. Its README identifies missing `.fst` companions, invalid vendor-folder characters and misleading SynthEdit vendor metadata as real edge cases. It does not claim complete automatic backup/installation; those are areas to harden instead of starting from scratch. Compatibility with the user's current FL 25 database still needs a test. [2]

## Proposed first version

Use FL Studio's existing verified scan as the source of plugin identities and roles, then preview a proposed folder layout such as `Effects/FabFilter`, `Effects/Waves`, `Effects/Universal Audio` and `Generators/Native Instruments`. Detect the actual user-data/database path; do not assume the default path.

Before applying changes, make a restorable database backup. Create vendor categories from the `.fst` entries and their available companions; do not move DLLs, VST bundles or AU components. Preserve existing custom favorites/default states, custom categories and thumbnails. Treat missing/ambiguous vendors as an explicit `Unknown Vendor` review queue, with editable aliases for naming variants. Do not guess plugin identity from a filename when verified metadata exists.

Repeated runs should be idempotent: add new entries without repeatedly nesting folders, duplicating the same plugin or overwriting custom presets. Use a manifest to distinguish tool-managed entries from the user's own categories. Any optional relocation/removal of old database entries requires a preview and a reversible plan.

## Acceptance before use

Test on a copied FL 25 database on the user's operating system. Check that vendor folders appear in FL's browser and add-plugin menus, instruments/effects remain correctly separated, selected plugins still load, new scans can be organized again, and undo restores the prior database exactly. Start as a companion utility run after FL's scan; in-FL menu integration is a separate feasibility question.

No scan, file move, installation, reminder or scheduled automation has been created by recording this brief.

## References

[1]: https://www.image-line.com/fl-studio-learning/fl-studio-online-manual/html/basics_externalplugins.htm "Image-Line: Installing plugins and managing the plugin database"
[2]: https://github.com/demberto/FL-PluginDB-Organiser "Existing FL Studio Plugin Database Organiser code and README"
