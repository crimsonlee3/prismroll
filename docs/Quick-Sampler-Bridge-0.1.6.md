# Quick Sampler bridge — first implementation

This development milestone adds a copied-PCM sample/MIDI package, an explicit sample-channel handoff, and a native Mac companion that validates the package and inspects the running Logic build. Automatic Logic mutation remains disabled until a real-Logic Accessibility fixture proves the destination controls and MIDI placement. This is a calibration build, not a claim that a standard MIDI drop instantiates Quick Sampler.

The package must preserve source PCM, musical timing, velocities, root note and trailing pattern length. It carries sample playback requirements explicitly; native slides, portamento, per-note expression and self-cut must not be silently translated. Quick Sampler Original import is the initial mapping because Apple documents Optimized as potentially changing tuning, loudness, length and loop points. No gain normalization or unrelated audio redesign is introduced.

The separate helper requests Accessibility only on an explicit button press, performs bounded read-only inspection, and saves a local diagnostic only when asked. It neither watches folders nor runs a daemon, sends network requests, enters global keystrokes, saves/closes projects, or changes existing tracks. The subsequent receiver state machine uses a uniquely tagged newly created track and stops on failed identity, cancellation or unsupported controls.

## References used

- [Apple Quick Sampler import and playback modes](https://support.apple.com/en-us/102041): Original/Optimized distinction, C3 default root, One Shot versus Classic and Flex behavior.
- [AXSwift](https://github.com/tmandry/AXSwift) and [UIElement implementation](https://github.com/tmandry/AXSwift/blob/main/Sources/UIElement.swift): explicit errors, typed values and messaging timeout patterns. Consulted as an architectural reference, not vendored.
- [Logic Pro MCP](https://github.com/koltyj/logic-pro-mcp): comparable native control channels and stated Logic UI/version limitations. No persistent services, polling cache or blind event-injection fallback is adopted.
