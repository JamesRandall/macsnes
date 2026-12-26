# MacSNES: SNES debugger

Debug SNES programs from VS Code, running in [MacSNES](../../README.md)'s window.

Press F5 in some 65816 source, or with a configuration like this in `launch.json`:

```json
{ "type": "macsnes", "request": "launch", "name": "Run", "program": "${workspaceFolder}/main.asm" }
```

MacSNES assembles `.asm` files itself. If you build with something else, make `program` the ROM and `symbols` its `.dbg` (from `ld65 --dbgfile`, which has your source lines) or `.sym` (from WLA DX or Asar). `"request": "attach"` joins whatever's running in the window.

There are breakpoints on lines, functions, instructions and data, with conditions, counts and log messages; stepping back and running backwards, over the last minute; registers (which you can change), memory and disassembly.

To install it from here: `npx @vscode/vsce package` in this folder, then *Install from VSIX…* in VS Code.
