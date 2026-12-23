# Precursor C64

A Commodore 64 emulator for [Precursor](https://precursor.dev), built on `precursor-appkit`. It runs PAL machines at full speed on Precursor's one-bit display: sprites, raster interrupts, smooth scrolling, all the picture modes, joysticks, disk images and saved states. There is no sound. It works line by line, not cycle by cycle, so programs that count single cycles will not look right.

Seven original programs are built in and run straight away. No Commodore ROMs are included: there is no BASIC until you supply your own ROM images (see Importing).

Not tested on a real device. The speeds below were measured on an emulated Precursor.

## Programs

| Program | What it does |
|---|---|
| Rooftops | Run across the town at night, jump the gaps, mind the chimneys and birds. Every night is faster. The best score is kept |
| Swarm | Thirty of them come down, and from the second wave on some dive at you. The best score is kept |
| Snake | Arrows or w a s d. An apple is 10 points, every ten apples it gets faster, and a hundred apples win. The best score is kept |
| Raster show | Colour bars, 24 sprites from a chip that has eight, and a line of text that scrolls by pixels |
| Plasma | Four sine waves added together, in 65 patterns of dots |
| Maze | Two curved tiles picked at random that always join up. Any key swaps curves for diagonals |
| Rain | Letters falling down forty columns |

Their 6502 source is in `core/programs`, with the small assembler that turns it into the `.prg` files (`python3 core/programs/build.py`). They run without any ROMs.

## Keys

Menu: Up and Down select, Enter starts, d deletes an imported program (press it twice), Backspace or F4 leaves the app. "Go on with ..." takes up the last program where you left it.

While a program runs:

| Key | Does |
|---|---|
| F4 | Pauses and opens the menu: save, load, joystick, other C64 keys, speed, picture, resets, back to the programs |
| F3 | Changes what the arrows and Space are: joystick 2, joystick 1, or the C64's own keys |
| Arrows, Space | The joystick and its fire button, or cursor keys and space |
| F1, F2 | The C64's F1 and F3. The menu has all eight |
| Letters, digits, signs, Enter, Backspace | The same on the C64 (Backspace is its DEL key) |
| Backtick | RUN/STOP |

The first time a program is seen reading a joystick port, the arrows become that joystick. Your own choice is remembered for each program.

Precursor tells an app that a key was pressed or repeats, but not that it was let go. So there are three feels for the joystick, in the pause menu:

- **Hold:** the stick stays pushed while the key repeats. A tap lasts half a second, because that is how long it takes until the first repeat.
- **Tap:** each press is a short push.
- **Keep going:** the stick stays pushed until you press another way, or the same way again.

Autofire is there too. The key in the middle of the arrows belongs to Xous and never reaches the app.

## What works

- **Processor:** all legal 6502 instructions and the undocumented ones with a known, stable result, decimal mode, page-crossing times, IRQ and NMI. An opcode that locks up a real C64 stops the program, and the screen says so.
- **Picture chip (VIC-II), line by line:** text, multicolour text, extended colour, both bitmap modes, smooth scrolling both ways, 38 columns and 24 rows, the four memory banks, raster interrupts, badlines and sprites that take time from the processor. Eight sprites with multicolour, both expansions, priorities, use on several lines, and both kinds of collisions with their interrupts.
- **Timers and ports (both CIAs):** timers once, repeating and chained, time of day clock with alarm, keyboard, both joysticks, NMI from the second chip and RESTORE.
- **Sound chip (SID):** nothing is played. Its registers can be written, and oscillator 3 and envelope 3 can be read, which games use for random numbers and timing.
- **Files:** `.prg`, `.p00`, `.t64` and `.d64` (35 or 40 tracks), with a list to pick from. LOAD and SAVE of a program through the KERNAL work with device 8, including `"*"`, patterns and `"$"`. What a program saves is kept beside the disk image, never in it.
- **Four saved places** for each program, and one more that is written whenever you leave, also when another app comes to the front. A saved place is replaced only when the new one is safely stored.
- **As fast as it can:** for waiting out slow parts.
- **Two resets:** one that keeps the memory, and one that starts the program again.

## The picture

The whole 320x200 picture is shown with some of its border, one C64 pixel to one Precursor pixel, or twice as tall. Sixteen colours become black and white by brightness, in one of three styles: lines, dots, or no greys. Text keeps its contrast: when two colours next to each other would look the same, one of them gives way.

## Speed

One C64 picture may take 20 ms. On an emulated Precursor, one takes 2 ms at the prompt, 4 to 7 ms in the built-in programs, and 10 ms in the heaviest scene made for the purpose (eight large multicolour sprites on every line, a busy processor). All of them ran at the full 50 pictures a second inside the machine.

What reaches the glass depends on how much of it changes: 13 to 22 pictures a second in Rooftops, about 19 in Rain, 10 to 17 in Swarm, 10 in the raster show, 5 in Maze, where every letter moves, and 2 to 3 in that heaviest scene. The emulated processor has a perfect cache, so a real device will be slower.

## Importing

Choose "Import a program, disk or ROM" on the menu. The screen shows a six-digit one-time code and the command to run on a computer on the same network. The code is the first line, the name the second:

```bash
(echo 123456; echo game.prg; cat game.prg) | nc ADDRESS 6464
(echo 123456; echo disk.d64; cat disk.d64) | nc ADDRESS 6464
(echo 123456; echo rom:basic; cat basic.rom) | nc ADDRESS 6464   # also rom:kernal, rom:chargen
```

ADDRESS is the Precursor's: open the shell and type `wlan status`. If your `nc` doesn't end by itself, add `-N`.

Nothing listens until that screen is open. The listener stops after one file, when you cancel, or after two minutes, and three wrong codes end it. A wrong or missing code stores nothing, and the sender is told so. The code only keeps others on the network from putting files here. **It is not encryption**: the code and the file cross the network in plain text.

A disk image or ROM that arrives cut short is refused. A `.prg` doesn't say how long it is, so if the sender's program is stopped in the middle, the first part can look like a whole one.

Names are 1 to 32 characters from `A-Za-z0-9 ._-`. ROM images must be exactly 8192 bytes (BASIC, KERNAL) or 4096 (character ROM). BASIC and KERNAL are used only as a pair. Storing a disk image takes about four seconds.

## Storage

PDDB dictionaries `c64.games` and `c64.roms`. Beside the imported files, `c64.games` holds keys that begin with `_`: best scores (`_best.`), saved places (`_state`, `_auto`, `_last`), what programs saved to disks (`_disk.`) and settings (`_setup.`, `_look`). Deleting an imported program deletes its keys too.

The storage can't be asked how full it is, and when it runs out of prepared space it stops everything to ask for the names of hidden bases. So the app counts the files that it can see, uses up to 3 MB (1.2 MB on the small storage of an emulator), and refuses an import that doesn't fit before writing any of it. Files in a basis that isn't open can't be counted. An import that the power goes out on is deleted at the next start.

## Limitations

- No sound.
- Changes in the middle of a line take effect for the whole line. Open side borders, FLI pictures, and demos that count cycles will look wrong or fail.
- Disks work through the KERNAL's LOAD and SAVE only. There is no disk drive processor and no serial bus: fast loaders, copy protection, and programs that read data files with OPEN do not work.
- No tape signal (`.tap`), no cartridges, no memory expansion, no NTSC machine, no paddles or mouse.
- Without ROMs there is no BASIC. Plain BASIC programs are refused with a sentence that says so. Machine code runs, with a small stand-in for the most used KERNAL routines.
- LOAD and SAVE with a real KERNAL were tested only with a stand-in made for the tests, because no Commodore ROM was at hand. The same goes for commercial games: none has been tried.
- Not tested on a real device.

## Testing

`cd core && cargo test` runs the tests: every instruction and its time, the chips, timers and collisions, all picture modes, disk and tape images, saved states, and the built-in programs, which are played by the tests. Broken files, damaged saved places and random programs are thrown at it by the thousand, and must never stop it. Importing is tested over real local connections: right, wrong and missing codes, dropped connections, files that are too big. The Klaus Dormann functional test is not included and has not been run here. To run it: `KLAUS_6502_BIN=/path/6502_functional_test.bin cargo test -- --ignored`.

`cargo run --release --example shots` takes pictures of a program on a computer.

## Building

Builds inside a [xous-core](https://github.com/betrusted-io/xous-core) tree. With [xous-dev-toolkit](https://github.com/tbcolby/xous-dev-toolkit):

```bash
bin/integrate --xous-root ~/xous-core --grade ~/Dev/precursor/precursor-c64
```

## Layout

```
core/src/cpu.rs, vic.rs, cia.rs, sid.rs, memory.rs   chips and bus
core/src/machine.rs, kernal.rs, disk.rs, prg.rs      frames, KERNAL stand-in, disks and tapes, imports
core/src/keyboard.rs, joystick.rs                    keys without releases
core/src/tones.rs, paint.rs                          16 colours to one bit, and few rectangles
core/src/state.rs, lz.rs, vault.rs                   saved places, packed and stored safely
core/src/rom_stub.rs                                 original stand-in font and start screen
core/src/programs.rs, core/programs/                 the built-in programs, their source and assembler
core/src/xfer.rs, room.rs                            receiving a file with a code, how much may be stored
src/main.rs, app.rs, import.rs, space.rs             GAM shell, screens, import thread, storage count
capture.py                                           Renode capture sequence (not yet run)
```

## Author

Tyler Colby, [Colby's Data Movers, LLC](https://colbysdatamovers.com). Licensed under the Apache License, Version 2.0 (see [LICENSE](LICENSE)).
