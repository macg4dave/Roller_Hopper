# Network Mapper

A Rust + Slint desktop local network mapper. The map starts empty. The discovery page scans the
IPv4 subnet you type for real with
[netscli-core](https://crates.io/crates/netscli-core): a ping sweep with the neighbour table and
mDNS names, then TCP/UDP probes and reverse DNS, with DNS-SD services, SSDP/UPnP declarations,
device type, OS family and card vendor. Discovery defaults to the IPv4 adapter carrying the
router/default gateway; choosing another adapter fills its subnet and directs multicast through
it. Found hosts can be added to the map one by one or imported together, and devices can be added
by hand. New, Open, Save and Save as keep the map in a
`.rhopper.json` project file. Use **Add note** on the map to write free-standing sticky notes.
Drag a note by its title bar, change its pastel colour with **Colour**, or delete it with the
bin button. Notes move and zoom with the map and are saved with the project. Settings → AI settings installs an AI
model (Qwen3-4B-Q4_K_M, 2.5 GB) into the user's application data folder,
loads one with [Candle](https://github.com/huggingface/candle), and runs it on an editable
prompt and sample device file. The AI runs only on an NVIDIA GPU with 8 GB or more, never on
the processor; elsewhere the app says the GPU is not supported. The app runs Qwen3 GGUF files
only; another one placed in that
`models` folder (`%APPDATA%\Network Mapper\models\` on Windows) or one folder down there is
listed beside it.

## Licence and roadmap

Roller Hopper is licensed under **GPL-3.0-or-later**; see [LICENSE](LICENSE) and
[licensing and reuse](docs/licensing.md) for third-party obligations and the previous MIT grant.
The [roadmap](docs/roadmap.md) assigns ideas from the [reuse review](docs/github-reuse-review.md)
to proposed milestones. No reviewed third-party implementation has been incorporated by this change.

## Run

```sh
cargo run
```

To start directly with the large checked-in stress-test project, use a release build:

```sh
cargo run --release -- --mock-data
```

This loads `mock-data/infrastructure.rhopper.json`. Use release mode when judging interaction
performance on this fixture; debug builds are intentionally unoptimised and can make its large
topology appear slow.

To inspect the checked-in physical, virtual, bridge, switch-port and VLAN example, run:

```sh
cargo run -- --network-map
```

This loads `mock-data/network-map.rhopper.json` through the same parser as Open.

The default build includes CUDA for running the AI on an NVIDIA graphics card. How to build,
including a build without CUDA (and so without AI) and a portable folder, is in
[docs/building.md](docs/building.md);
what to install first and the crates used are in
[docs/dependencies.md](docs/dependencies.md). Installing and running a built copy, for end
users, is in [docs/installing.md](docs/installing.md).

The models under `tools/a.i.testmodels/` are development assets for the GPU smoke tests:
`Qwen3/` is a copy of the application AI and `Qwen3_0.6B/` a small Qwen3 for quick checks.

## Arranging the map

The overview shows machine panels with interface sockets, inside rounded bubble groups where
membership has been assigned. Guests stay inside their host. Use a panel's arrow or double-click
its header to explore a machine: its VMs and interfaces appear inside a boundary, and connected
resources outside it appear as blue exterior nodes. Open an exterior node to explore its machine.
Sockets on the outline mark where those wires cross the workspace boundary and select the same
underlying interfaces as the sockets on the panels.
Use the breadcrumb buttons at the top to return; each view remembers its camera and selection.

Drag a panel's header, or a card from the device list onto its visible workspace, to place it
freely. Moving a panel keeps its connections and leaves other panels in place. Each workspace
has independent positions saved in the project. **Arrange automatically** arranges the current
view while preserving overview bubble members. **Undo map edit** restores the latest placement,
arrangement or connection edit. Undo is one step, is not saved, and is guarded against later edits.

To change connections deliberately, enable **Connect sockets**, choose a connection kind, then
select the source and destination sockets. Invalid endpoints leave the network unchanged. Cable,
virtual, bridge and routed links have different colours; selecting a socket highlights its links.
Interface rows show recorded VLAN membership. Creating a wire never runs a command.

To organise machines spatially, click **Add bubble group** and enter a name. Select a device,
then use **Move selected here** inside a bubble. **Move selected out** removes membership.
Membership is explicit: dragging a panel keeps it, and the bubble expands to contain the panel.
**Explore bubble** opens its members and exterior connections in their own workspace.

Drag the bubble's upper-left grip to move it with all its members; use the lower-right grip to
resize it. The frame cannot shrink over its devices. Edit its name or colour in the header.
Removing a bubble keeps the devices and connections. Group names and colours are shared with
the existing group editor; bubble membership is independent of roles and VM hosts. Group moves,
resizes and membership changes support **Undo map edit**. Automatic arrangement preserves bubbles
and their members' positions.

Select a device or one of its cards, then use **Link selected device** on a canvas note to
attach it to that machine. The note's device button selects the machine again; the unlink
button makes the note free-standing. Renaming the device updates the button. Removing the
device preserves the note's text and placement and clears its link.
Notes created inside a machine link to it automatically. Machine and bubble views show their
linked notes; the overview retains access to every note. Select a member before adding a note
inside a bubble.

Project saves now use format version 7. Versions 1–6 still open; earlier app versions cannot
open a version 7 save. Old saved card positions seed machine-panel placement where available.

Private-project projection acceptance can be run separately with
`cargo test local_private_workspace_projects -- --ignored`; its aggregate result stays under
the ignored `site/` folder.

## Icons

Device and role icons come from the `icons/` folder. Every SVG file in it can be picked in the
app's icon picker, named after its file (`Fish tank.svg` shows as "Fish tank"). Each subfolder
becomes a heading over its icons; deeper folders are not read. Icons added while the app runs
appear the next time the picker opens.

Use single-colour line art: icons are tinted to show status and selection, so a coloured icon
shows as one solid colour. A built app looks for an `icons` folder beside its executable; under
`cargo run` it uses the one in this repository.

## Languages

All UI text is translatable. To add or change a language, see
[translations/README.md](translations/README.md).

## Project layout

```text
src/main.rs        wiring only: build state, create window, connect callbacks, run
src/ui.rs          Slint-generated types only (lint-exempt; never add code here)
src/model/         pure data and logic (devices with their network cards; the map's tree of
                   network cards and the joins beside it, Layer 2 segments, roles, groups,
                   layout; the discovery run's record) — no Slint imports
src/scan.rs        the real scan on its own Tokio threads, and in scan/ this computer's
                   subnet, the port lists, mDNS, SSDP/UPnP, the type and OS rules, and turning what a
                   host answers into model data — no Slint imports
src/ai.rs          the AI models offered, pinned by revision and hash, where they are
                   installed, the user's own GGUF files, the prompt and sample; ai/ downloads
                   and checks them and runs the loaded one with Candle, on the GPU only (CUDA) — no
                   Slint imports
src/ai_settings.rs the AI settings window: install, load/unload, GPU switch and Run in the
                   background
src/project.rs     the project file: its versioned format, the checks Open makes, safe saving
src/mock_data.rs   the tests' sample network, and in mock_data/ the hosts a test run finds
src/ui_bridge.rs   the app state and selection, wiring every Slint callback to it
src/ui_bridge/     edit/ (device, card, card move, port, role, group and segment edits), map/ (layout, dragging,
                   lines, motion), discovery (running a scan), project (New, Open, Save and
                   the unsaved-changes question), view/ (sending state to
                   the UI), model ↔ Slint conversion, reading the icon folder, choosing the
                   language
ui/                .slint files: app window, panels, canvas, edit and discovery pages,
                   AI settings window, components/, theme
ui/icons/          icons that are part of the UI (buttons, logo), compiled in
icons/             device icons for the picker, read at run time (see above)
translations/      all UI text: one gettext .po file per language (English in en/)
docs/agents/       the agent guides indexed by AGENTS.md
```

Development tooling is a separate crate in `tools/`, run with `cargo tool`. Use
`cargo tool checks gate` for the tools and app quality gates, `cargo tool text --help` for
text editing, or `cargo tool icons audit` to check the icon library's paths and identifiers.
Each task area has its own folder and README; see [tools/README.md](tools/README.md).

## Contributing (humans and AI agents)

Read [AGENTS.md](AGENTS.md) first. It indexes the guides in [docs/agents/](docs/agents/) — the
product brief, the Rust/Slint standards, the delete → combine → add workflow and how agents share
the repo — and holds the quality gate every change must pass:

```sh
cargo fmt --all --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets
cargo build
```
