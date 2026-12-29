Lightweight osu!standard Beatmap Editor
Project Design & Technical Specification

Status: Initial specification
Target platform: Linux Mint
Primary architecture: Rust desktop application
Compatibility target: Latest osu!stable editor
Project objective: A performant, memory-safe, standalone replacement for the osu!stable beatmap editor.

1. Project Overview

Develop a lightweight, resource-efficient desktop application that reproduces the functionality and editing workflow of the osu!stable standard beatmap editor.

The application should allow users to create, edit, and save osu!standard beatmaps while maintaining compatibility with existing .osu files.

The primary motivation is to eliminate the performance and thermal problems experienced when using the osu!stable editor on lower-powered hardware.

The application should feel sufficiently similar to osu!stable that switching between the two applications does not introduce noticeable differences in editing workflow or beatmap behaviour.

Pixel-perfect visual reproduction is not required. Functional and behavioural compatibility is substantially more important.

1.1 Primary objectives
Reproduce osu!stable beatmap editing functionality.
Maintain compatibility with existing .osu beatmaps.
Minimize CPU usage, memory consumption, and unnecessary background processing.
Use memory-safe implementation practices.
Maintain a responsive 60 FPS editing interface.
Support the default osu!stable editor keyboard shortcuts.
Operate as a standalone Linux desktop application.
1.2 Non-objectives

The following features are explicitly outside the scope of this project:

Beatmap selection menu.
Beatmap playtesting.
Beatmap submission.
Storyboarding.
Skinning.
BPM detection.
Full osu! client functionality.
Gameplay functionality unrelated to editor preview and hitsound playback.

Do not implement these features unless explicitly requested later.

2. Target Hardware

The initial development and performance target is:

Component	Specification
Laptop	Microsoft Surface Laptop 2
CPU	Intel Core i7-8650U
CPU architecture	x86-64
RAM	16 GB DDR3 1867 MT/s
GPU	Intel UHD Graphics 620
Operating system	Linux Mint

The application must run comfortably on this hardware without excessive thermal load.

2.1 Performance objectives

Initial engineering targets:

Metric	Target
Idle RAM	Under 100 MB
Typical editing RAM	Under 200 MB
Idle CPU usage	Near 0%
Typical editing CPU usage	Generally under 10%
Rendering	Stable 60 FPS
Audio playback	Low latency
Background activity	Minimal

These are targets, not hard acceptance criteria. Actual performance must be measured on the target hardware.

Performance optimization should prioritize eliminating unnecessary work rather than introducing premature complexity.

3. Technology Stack
3.1 Primary language: Rust

Rust is the preferred implementation language.

Reasons:

Memory safety without garbage collection.
Predictable performance.
Strong ownership and borrowing model.
Suitable for long-running desktop applications.
Good support for low-level graphics and audio operations.
Excellent automated testing ecosystem.

Avoid unsafe Rust unless absolutely necessary and thoroughly justified.

3.2 Proposed libraries

The following are initial candidates, not mandatory choices. Verify current compatibility and maintenance before committing to dependencies.

Responsibility	Candidate
Language	Rust
Window management	SDL3
GUI	egui
Graphics	Custom rendering through SDL3 or a suitable GPU backend
Audio	SDL3 audio or another suitable low-latency audio library
Serialization	Custom .osu parser and serializer
Testing	Rust built-in test framework
Profiling	cargo-flamegraph / perf

Avoid heavyweight frameworks such as Electron.

The playfield should use custom rendering rather than representing every hit object as an individual GUI widget.

The GUI should remain compatible with Linux tiling window managers.

3.3 Dependency philosophy
Minimize external dependencies.
Prefer mature, well-maintained libraries.
Avoid unnecessary abstractions.
Keep the rendering and audio paths efficient.
Do not introduce dependencies without a clear purpose.
4. Application Interface

The interface should closely reproduce the osu!stable standard beatmap editor.

4.1 Main interface

The application should use a single-window layout.

The main interface should contain:

Beatmap playfield.
Timeline.
Object placement controls.
Editing toolbar.
Selection controls.
Relevant beatmap information.

The object placement interface and timeline should closely resemble osu!stable.

Secondary interfaces, such as timing-point configuration and difficulty settings, do not need to be visually identical.

They may be implemented as dialogs or integrated panels.

4.2 Window management

The application must work well with tiling window managers.

Avoid requiring multiple independently positioned windows.

The main editor should remain usable when resized and should not depend on fixed window dimensions.

5. Beatmap Compatibility

This is one of the most important requirements.

The application must read and write standard osu!standard .osu files.

The latest osu!stable behaviour is the compatibility target.

5.1 File handling

Support:

Loading existing .osu files.
Saving modified .osu files.
Creating new difficulty files.
Switching between difficulties.
Preserving relevant beatmap metadata.
Maintaining shared beatmap-set information.
Handling existing timing points and hit objects.
Preserving unsupported or unmodified metadata wherever possible.

Do not silently discard unknown fields or information that the application does not currently understand.

Prefer a loss-minimizing parser and serializer.

5.2 Internal representation

Use an internal beatmap representation rather than editing raw file text directly.

The internal representation should include:

General settings.
Editor settings.
Metadata.
Difficulty settings.
Events that are in scope.
Timing points.
Hit objects.
Hit sounds.
Slider control points.
Combo colours.
Relevant editor state.

Keep parsing, internal state, and serialization separate.

5.3 Compatibility testing

Use real beatmaps generated by osu!stable as reference fixtures.

A beatmap should be loadable, editable, saved, and reopened in both applications.

Where possible, compare the resulting gameplay-relevant data rather than relying exclusively on textual file comparisons.

6. Hit Objects

All three osu!standard hit-object types must be supported.

6.1 Circles

Support:

Placement.
Selection.
Movement.
Deletion.
Copying and pasting.
Bulk editing.
Hitsound assignment.
Combo assignment.
6.2 Sliders

Support:

Slider creation.
Slider selection and modification.
Control-point editing.
Slider length adjustment.
Repeat count adjustment.
Slider hitsounds.
Slider edge sounds.
Slider edge sample sets.

Implement all relevant slider curve types:

Linear.
Bezier.
Perfect circle.
Catmull-Rom.

Slider calculations must reproduce osu!stable behaviour rather than merely implement mathematically correct curves.

Important compatibility considerations:

Repeated Bezier control points and segment splitting.
Curve truncation and extension.
Pixel-length handling.
Slider repeats.
Slider span calculations.
Slider tick calculations.
Inherited timing-point interactions.

Cache slider geometry and invalidate caches only when relevant properties change.

6.3 Spinners

Support:

Creation.
Start and end timestamps.
Selection.
Movement.
Copying and pasting.
Deletion.
Serialization.
7. Timing System

Timing-point support is essential.

Implement:

Uninherited timing points.
Inherited timing points.
BPM changes.
Beat subdivisions.
Time signatures where applicable.
Sample sets.
Sample volume.
Timing-point offset adjustments.
Timing-point insertion and deletion.
Timing-point editing.
Timing-line visualization.

Ensure correct distinction between uninherited and inherited timing points.

Support switching between difficulties without corrupting timing information.

7.1 Snapping and quantization

Implement beat snapping and configurable subdivisions.

Examples:

1/1.
1/2.
1/3.
1/4.
1/6.
1/8.
1/12.
1/16.
1/24.
1/32.

Objects should snap to the appropriate beat subdivision based on the active timing context.

The user should be able to change the active subdivision.

8. Hitsounding

Hitsounding must be compatible with osu!stable.

Support:

Normal hitsounds.
Whistle hitsounds.
Finish hitsounds.
Clap hitsounds.
Normal sample sets.
Addition sample sets.
Custom sample filenames.
Timing-point sample sets.
Sample volume where supported by the .osu format.
Slider edge sounds.
Slider edge sample sets.

Hitsounds should play during editor audio playback.

Do not implement separate buttons for testing individual hitsounds.

Per-object sample volume is not required.

Hitsound behaviour should follow osu!stable conventions.

9. Combo Colours and Colour Editing

Support:

Default combo colours.
Custom combo colours.
Editing combo colours.
Adding and removing combo colours.
Combo colour assignment.
Combo numbering.
Combo resets.
Relevant object-level colour behaviour.

The user refers to this functionality as colourhaxing.

Preserve the colour definitions in the .osu file.

10. Difficulty Settings

Support modifying all standard osu!standard difficulty settings:

Circle Size (CS).
Approach Rate (AR).
Overall Difficulty (OD).
HP Drain (HP).
Slider Multiplier.
Slider Tick Rate.

Changes must serialize correctly.

Support switching between difficulties.

Difficulty settings can be implemented in a simple configuration dialog or panel.

Visual reproduction of osu!stable's secondary difficulty window is not necessary.

11. Clipboard System

Clipboard behaviour is particularly important.

Implement two distinct clipboard representations.

11.1 Internal clipboard

When objects are copied inside the application, preserve their complete editable data.

This includes:

Object type.
Object position.
Timestamp.
Hitsounds.
Slider control points.
Slider length.
Slider repeats.
Slider edge sounds.
Spinner duration.
Relevant object properties.
Combo-related information where applicable.

Pasting internally should reproduce the complete selected pattern.

Support pasting:

At another timestamp.
Into another location in the current difficulty.
Into another difficulty.
With appropriate timestamp conversion and relative positioning.

Preserve relative timing between selected objects.

11.2 External text clipboard

When a selection is copied into an external text editor, produce a human-readable representation.

Example:

01:26:101 (1,2,3)

This represents:

Timestamp: 01:26:101.
Position: X=1, Y=2, Z=3.

The exact text format should be validated against the desired osu!stable behaviour.

The external representation should be useful for manually inspecting and sharing object positions and timestamps.

Support pasting valid external text back into the application where practical.

Do not assume that the external text representation contains sufficient information to reproduce complete sliders or hitsounds.

Internal clipboard data must remain full-fidelity.

11.3 Clipboard interoperability

Investigate how osu!stable represents copied objects in the system clipboard.

If it uses multiple clipboard formats, reproduce that behaviour where feasible.

This is important for interoperability with osu!stable.

12. Editing Operations

Support the normal osu!stable editing workflow.

Required functionality:

Single-object selection.
Multi-object selection.
Selection movement.
Selection deletion.
Copying.
Pasting.
Bulk hitsound editing.
Bulk colour editing.
Object property editing.
Object rotation.
Object scaling.
Timestamp adjustments.
Undo.
Redo.
Beat snapping.
Timeline navigation.

All editing operations should work with the internal clipboard and command system.

12.1 Undo/redo

Implement a reliable undo/redo system.

Prefer command-based editing operations or another efficient approach that avoids repeatedly copying the entire beatmap.

Undo and redo should preserve all relevant object properties.

13. Audio Playback

Support audio playback for the currently loaded beatmap.

Required functionality:

Play.
Pause.
Seek.
Timeline scrubbing.
Audio position synchronization.
Hitsound playback during preview.

Placing objects while the song is playing is explicitly unnecessary.

Prioritize accurate audio synchronization and low latency.

Avoid excessive polling or unnecessary background work.

14. Keyboard Shortcuts

Reproduce the default osu!stable editor keyboard shortcuts.

This is a compatibility requirement.

Do not invent a new shortcut scheme unless absolutely necessary.

Investigate and document the current stable keybindings before implementing them.

Support keyboard shortcuts for:

Object creation.
Object selection.
Object movement.
Deletion.
Copy.
Paste.
Undo.
Redo.
Timeline navigation.
Snapping.
Zoom.
Timing-point operations.
Other commonly used editor operations.

Where shortcuts depend on application context, reproduce the appropriate context-sensitive behaviour.

15. Performance and Memory Management

Performance is a fundamental design requirement.

Avoid unnecessary work.

15.1 Rendering
Use a custom playfield renderer.
Avoid a GUI widget per hit object.
Cache slider geometry.
Avoid unnecessary redraws.
Render only what is visible where practical.
Avoid unnecessary texture recreation.
Keep UI rendering separate from beatmap data processing.
15.2 Memory
Use Rust's ownership system effectively.
Avoid unnecessary heap allocations.
Reuse temporary buffers where appropriate.
Avoid excessive cloning of beatmap objects.
Keep undo/redo storage efficient.
Release unused audio and graphics resources.
Avoid unbounded caches.
15.3 CPU
Avoid continuous polling when event-driven alternatives exist.
Avoid recalculating slider geometry every frame.
Avoid unnecessary background threads.
Avoid expensive work in rendering loops.
Profile before optimizing.

The application should remain cool and responsive during normal editing.

16. Suggested Project Architecture

Keep the project modular.

Suggested initial module structure:

text
src/
├── main.rs
├── app/
│   ├── mod.rs
│   ├── state.rs
│   └── commands.rs
├── beatmap/
│   ├── mod.rs
│   ├── parser.rs
│   ├── serializer.rs
│   ├── metadata.rs
│   ├── difficulty.rs
│   ├── timing.rs
│   └── objects/
│       ├── mod.rs
│       ├── circle.rs
│       ├── slider.rs
│       └── spinner.rs
├── editor/
│   ├── mod.rs
│   ├── selection.rs
│   ├── clipboard.rs
│   ├── snapping.rs
│   ├── undo.rs
│   └── tools.rs
├── rendering/
│   ├── mod.rs
│   ├── playfield.rs
│   ├── timeline.rs
│   ├── sliders.rs
│   └── hit_objects.rs
├── audio/
│   ├── mod.rs
│   ├── playback.rs
│   └── hitsounds.rs
├── input/
│   ├── mod.rs
│   └── keybindings.rs
└── ui/
    ├── mod.rs
    ├── toolbar.rs
    ├── timing.rs
    └── difficulty.rs


This is an initial organizational suggestion. Adjust it when there is a clear architectural reason.

17. Development Roadmap

Develop incrementally.

Do not attempt to implement every feature simultaneously.

Phase 1: Foundation
Initialize Rust project.
Establish GUI and window management.
Establish rendering backend.
Implement basic application state.
Implement .osu parsing.
Implement .osu serialization.
Create test fixtures.
Verify round-trip compatibility.
Phase 2: Basic Editor
Render circles.
Render sliders.
Render spinners.
Implement playfield coordinate transformations.
Implement timeline.
Implement object selection.
Implement object placement.
Implement object movement and deletion.
Phase 3: Timing and Sliders
Implement timing points.
Implement beat snapping.
Implement slider geometry.
Implement all slider curve types.
Implement slider repeats and ticks.
Validate behaviour against osu!stable.
Phase 4: Editing Workflow
Implement copy and paste.
Implement external clipboard representation.
Implement multi-object selection.
Implement bulk editing.
Implement undo and redo.
Implement default keybindings.
Phase 5: Audio and Hitsounding
Implement audio playback.
Implement seeking.
Implement timing synchronization.
Implement hitsound playback.
Implement custom samples.
Implement slider edge sounds.
Phase 6: Advanced Features
Combo colours.
Difficulty configuration.
Multiple difficulty switching.
Advanced object editing.
Timing-line configuration.
Additional stable-compatible editing features.
Phase 7: Compatibility and Optimization
Test real-world beatmaps.
Test save/reopen behaviour.
Compare against osu!stable.
Profile CPU usage.
Profile memory usage.
Optimize rendering.
Test on target laptop.
Fix behavioural discrepancies.
18. Testing Strategy

Testing is essential.

Use real osu!stable-generated beatmaps as fixtures.

Test the following independently:

Parser correctness.
Serializer correctness.
Load/save round trips.
Timing-point calculations.
Slider geometry.
Slider length and repeats.
Hitsound serialization.
Clipboard serialization.
Timestamp conversion.
Undo/redo correctness.
Difficulty switching.
Compatibility with osu!stable.

Include automated regression tests for any discovered compatibility issues.

Where possible, open saved beatmaps in osu!stable to verify that their behaviour remains correct.

Never assume that a mathematically correct implementation is automatically compatible with osu!stable.

19. Development Principles

These principles should guide all implementation decisions.

Compatibility takes priority over visual perfection.
Correctness takes priority over premature optimization.
Performance is a fundamental architectural requirement.
Memory safety is mandatory.
Prefer simple implementations over unnecessary abstraction.
Avoid implementing out-of-scope functionality.
Do not silently discard unsupported beatmap data.
Test changes against real beatmaps.
Keep the application usable throughout development.
Document compatibility assumptions.
Profile before undertaking complex optimizations.
20. Definition of Success

The project will be considered successful when:

It can load existing osu!standard beatmaps.
It can display and edit circles, sliders, and spinners.
Slider geometry behaves consistently with osu!stable.
Timing points and snapping behave correctly.
Hitsounds work during audio preview.
Difficulty settings can be modified.
Multiple difficulties can be edited.
Internal and external clipboard behaviour works.
Default osu!stable editing shortcuts are supported.
Saving produces beatmaps that remain compatible with osu!stable.
Undo/redo works reliably.
The application runs smoothly on the target Surface Laptop 2.

The ultimate goal is an application that can replace osu!stable's standard beatmap editor for normal mapping workflows without the excessive resource consumption experienced with the original editor.