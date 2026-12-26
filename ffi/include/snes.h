// The emulator core (Rust) as C: see ffi/src/lib.rs.
#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

/// A console with a cartridge in, its debugger and rewind. Use it from one thread at a time.
typedef struct SNESSession SNESSession;

#define SNES_SOUND_RATE 32000
#define SNES_THUMB_WIDTH 80
#define SNES_THUMB_HEIGHT 60

/// From JSON: {"path": a ROM or a program's source, "region": "auto", "ntsc" or "pal"}.
/// NULL if it can't, with why in `error` (free it with snes_string_free).
SNESSession *snes_new(const char *description, char **error);
void snes_free(SNESSession *s);
void snes_string_free(char *s);
void snes_bytes_free(uint8_t *p, size_t length);

/// Runs for at most `clocks`: 0 it did, 1 a frame ended, 2 the debugger stopped it.
int32_t snes_run(SNESSession *s, uint64_t clocks);
uint64_t snes_now(const SNESSession *s);
/// Its clocks, a second.
double snes_hz(const SNESSession *s);
double snes_refresh_rate(const SNESSession *s);
/// Whether the program's stopped the processor for good.
bool snes_crashed(const SNESSession *s);
/// The last whole frame, RGBA, until it next runs: 256 or 512 across, 224 to 478 down.
const uint32_t *snes_frame(const SNESSession *s, uint32_t *width, uint32_t *height, uint64_t *number);
/// Video memory as a picture, RGBA: "tiles", "map", "sprites", "sprite", "palette" or "screen". Free it with snes_bytes_free. NULL if there isn't one.
uint8_t *snes_picture(const SNESSession *s, const char *what, const char *arguments, uint32_t *width, uint32_t *height, size_t *length);
/// Takes the sound made since last time: 32 kHz, left and right. Says how many numbers.
size_t snes_audio(SNESSession *s, int16_t *out, size_t max);

/// Port 0 or 1; kind 0 none, 1 a controller, 2 a mouse, which has also moved so far.
void snes_input(SNESSession *s, uint32_t port, uint8_t kind, uint16_t buttons, int16_t dx, int16_t dy);

/// Everything else, as JSON: {"ok": …} or {"error": "…"}. With no session, the few that don't need one.
char *snes_command(SNESSession *s, const char *name, const char *arguments);
void snes_peek(const SNESSession *s, uint32_t address, uint8_t *out, size_t length);
bool snes_poke(SNESSession *s, uint32_t address, const uint8_t *data, size_t length);

/// Free it with snes_bytes_free.
uint8_t *snes_save_state(SNESSession *s, size_t *length);
/// NULL if it worked, or why it didn't.
char *snes_load_state(SNESSession *s, const uint8_t *data, size_t length);

/// The cartridge's own memory. Free it with snes_bytes_free.
uint8_t *snes_ram(const SNESSession *s, size_t *length);
bool snes_load_ram(SNESSession *s, const uint8_t *data, size_t length);

/// A small picture of a moment there is to go back to, and when it was.
uint64_t snes_thumbnail(const SNESSession *s, size_t index, uint32_t *out);
