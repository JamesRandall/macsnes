# MacSNES

A Super Nintendo emulator for the Mac and Linux: a Rust core with a native app for each (SwiftUI and Metal, or GTK 4 and libadwaita), a Game Library, a debugger that steps backwards, and an MCP server for AI agents.

![The welcome screen](docs/welcome.jpg)

It comes with three small programs of its own, so there's something to run. It doesn't come with games: use cartridges you own.

MacSNES is a sibling of the [Acorn Playground](https://acornplayground.org) emulators, and is built the way they are:

- **[MacBeeb](https://github.com/acorn-playground/macbeeb)**: the BBC Micro
- **[MacElk](https://github.com/acorn-playground/macelk)**: the Acorn Electron
- **[MacArch](https://github.com/acorn-playground/macarch)**: the Acorn Archimedes

You can try all three in your browser at [acornplayground.org](https://acornplayground.org).

## Build and run

You need macOS 26, Xcode 26 and Rust (`rustup`, with the `aarch64-apple-darwin` target, and `x86_64-apple-darwin` for universal builds).

```sh
scripts/build-app.sh && open build/MacSNES.app
DEV=1 scripts/build-app.sh      # while working on it: quicker
```

`scripts/release.sh` makes a signed and notarised release.

### On Linux

MacSNES is a GNOME app on Linux, with the same core, library, debugger and agent tools. Releases have a `.deb` for Ubuntu and Debian (26.04's libraries or later) and a `.tar.xz` with an installer for others, for Intel and Arm. To build it you need Swift 6.2, Rust, GTK 4 and libadwaita:

```sh
scripts/linux-deps.sh           # what it builds against
scripts/install-linux.sh        # builds it, and installs it in ~/.local
```

Shortcuts use Ctrl where this page has ⌘. [docs/linux.md](docs/linux.md) has the rest.

## The app

![Bricks, one of the programs that come with it](docs/console.jpg)

- **Welcome screen**, with ways into the console, the library and the debugger. Choose what opens first at its foot.
- **Cartridges**: SFC, SMC, FIG and SWC, with or without a copier's header. **Source**: `.asm` files are assembled and run. Open one, drop it on the window, or double-click it in the Finder.
- **Game Library** (⌘L): drag in ROMs or whole folders. They stay where they are. Covers are yours to choose. The Classics shelf is a Top 25 that lights up as you add your own.
- **States**: Quick Save ⌘S, Quick Load ⌥⌘S, four slots, or files. Games continue where you left them.
- **Saved games**: a cartridge's battery memory is kept as an `.srm` file, which you can copy in and out.
- **Rewind** (⌘Z, or ⌥⌘Z for the timeline) over the last minute.
- **Controllers**: anything that works with your Mac, for two players. Or the keyboard: arrows, X is B, C is A, Z is Y, S is X, A and D are L and R, Return Start, Space Select. Change them in Settings. Your mouse can be the SNES's.
- American and European timing, sharp, smooth or CRT display, screenshots, movies, full speed.

## The debugger (⌘D)

![The debugger, stopped at the end of a picture](docs/debugger.png)

Disassembly with your source lines, for the 65816 and the sound processor; an editor for every kind of memory; registers, the call stack and the hardware. Breakpoints on code, reads, writes, interrupts, crashes and lines of the picture, with conditions, counts, and messages instead of stopping. Step over F6, into F7, out F8, a frame F9, **back ⇧F7**, and run backwards to a breakpoint ⇧F5. Trace, profile, and change instructions as it runs.

**Video Memory** (⇧⌘D) shows the backgrounds, tiles, sprites and colours. **Hardware** shows each register written on the way down the picture, the eight voices (click one to silence it), and DMA.

Expressions work wherever an address does: `x + 4`, `w[$FFFC]`, `Main`. Symbols come from the assembler, or from ca65's `.dbg` and WLA DX's or Asar's `.sym` files.

**VS Code**: `Tools/vscode` is an extension that debugs in the app's window. Any editor with DAP can use `macsnes-mcp --dap --attach`.

## AI agents (MCP)

MCP ▸ Connect an AI Agent… has the command for Claude Code or Codex. With `--attach` agents use the console in the window as you watch, and the Activity Log shows what they did; without it, `macsnes-mcp` has a hidden one of its own. There are tools to play, look, search memory, set breakpoints, step, patch, trace and profile.

## Layout

| | |
|---|---|
| `core/` | The console, in Rust: the 65816, the picture, DMA, the SPC700 and its sound, cartridges and their chips; rewind, debugger, assembler, symbols. `session.rs` puts them behind named commands |
| `ffi/` | The C interface Swift uses |
| `cli/` | `macsnes-cli`: runs, inspects and measures without a window |
| `resources/programs/` | Hello, Flying and Bricks, in 65816 source |
| `Apps/SNESKit` | Swift over the C interface |
| `Apps/MacSNES` | The app; its Linux interface is in `Linux/` |
| `Apps/System` | The libraries it uses on Linux |
| `Tools/SNESAgent`, `Tools/macsnes-mcp` | MCP and DAP |

The core is deterministic: the same input gives the same machine to the cycle, which is what makes rewind and stepping backwards work.

## Tests

```sh
cargo test --profile quick                    # the core
swift test                                    # the agent tools (after scripts/build-core.sh)
Tests/scripts/agents.py mcp build/MacSNES.app/Contents/MacOS/macsnes-mcp resources/programs/Bricks.asm
Tests/scripts/agents.py dap build/MacSNES.app/Contents/MacOS/macsnes-mcp resources/programs/Bricks.asm
MACSNES_SELFTEST=FOLDER build/MacSNES.app/Contents/MacOS/MacSNES
```

The last goes through the app's windows, and leaves pictures and `results.txt` in the folder. It keeps its settings and files apart from yours.

The core's own tests cover stepping and going back, states, breakpoints, DMA, cartridges and controllers. Besides those, it passes the SingleStepTests for the 65816 and the SPC700 (up to 100,000 cases for each instruction). Of the 156 pictures that come with Peter Lemon's SNES test programs, 112 come out identical; most of the others are of things that move or need a button pressed, and a few haven't been explained.

## What it doesn't do yet

- The S-DD1, SPC7110, CX4, DSP-2, 3 and 4, OBC-1, S-RTC and ST01x chips, so the few games with them won't run. MSU-1 isn't there either.
- The Super Scope and multitaps.
- The SA-1 has had only a small test of its own.

## Thanks

To the authors of [SingleStepTests](https://github.com/SingleStepTests), and to Peter Lemon for [SNES test programs](https://github.com/PeterLemon/SNES). Licences are in `Licences/`.

MacSNES is free under the GPL, version 3 or later. Super Nintendo is a trademark of Nintendo, which has nothing to do with this.

## Licensing

This project is publicly distributed under the GNU General Public License, version 3 or later.

James Randall, as copyright holder, retains the right to distribute and license his original code under alternative terms, including incorporation into proprietary commercial products published under the Playable Things brand.

Third-party components remain subject to their respective licences. This statement does not alter the rights granted to recipients under the GNU General Public License.
