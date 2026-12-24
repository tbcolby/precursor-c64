# Precursor C64

A Commodore 64 emulator for [Precursor](https://precursor.dev), built on `precursor-appkit`. It runs PAL machines at full speed on Precursor's one-bit display: sprites, raster interrupts, smooth scrolling, all the picture modes, joysticks, sound, disk images and saved states. It draws a line at a time, and goes cycle by cycle where a program changes something in the middle of one, so split lines and open borders work.

Fourteen original programs, a BASIC and six games by other people are built in and run straight away. No Commodore ROMs are included. The BASIC was written for this app, from the documented behavior of the language.

Not tested on a real device, and nobody has heard its sound on one. The speeds below were measured on an emulated Precursor.

## Programs

| Program | What it does |
|---|---|
| The wild wood | Is an offer from a record shop genuine? A true post-quantum signature check (SLH-DSA-SHA2-128s) as a walk over seven bridges. There is a shop at the end only if it is. f walks faster, t fakes the offer. Made for [7 Bridges Records](https://7bridgesrecords.com) |
| Rooftops | Run across the town at night, jump the gaps, mind the chimneys and birds. Every night is faster. The best score is kept |
| Swarm | Thirty of them come down, and from the second wave on some dive at you. The best score is kept |
| Lamplighter | Walk the town and light every lamp, while gusts of wind blow them out again, and you too if they catch you. Five towns, more wind each night. The best score is kept |
| Skates | Catch all the stars on the ice. You slide until something is in the way. Thirty levels, and each says in how few moves it can be done. Space takes moves back. How far you came is kept |
| Snake | Arrows or w a s d. An apple is 10 points, every ten apples it gets faster, and a hundred apples win. The best score is kept |
| Party | Eight balls that make shapes, two dancers in time with the tune, and letters a third of the screen high. Type a name, and they say it |
| Make a tune | Write music for the three voices and hear it while you write. What you make becomes a program that plays by itself, see [Make a tune](#make-a-tune) |
| Tune box | Seven tunes for the sound chip, and a piano that shows what its three voices play. 1 to 7 pick one, Space the next |
| No edges | A sunset at sea without a border around it: the ships sail on where a C64's picture normally ends. Four rows of eight sprites; where they pass, the border is kept from beginning. Space puts it back |
| Raster show | Color bars, 24 sprites from a chip that has eight, and a line of text that scrolls by pixels |
| Plasma | Four sine waves added together, in 65 patterns of dots |
| Maze | Two curved tiles picked at random that always join up. Any key swaps curves for diagonals |
| Rain | Letters falling down forty columns |

The 6502 source of all but the first is in `core/programs`, with the small assembler that turns it into the `.prg` files (`python3 core/programs/build.py`). They run without any ROMs. `skates.py` searched for the levels of Skates and solved them. The tests work out the fewest moves once more, by themselves, and play every level to its end.

## BASIC

"BASIC" on the menu starts the machine without a program. Type a line and press Enter: one with a number becomes part of the program, one without is done at once.

```
10 PRINT "HELLO ";
20 GOTO 10
RUN
```

` stops it, CONT goes on. F1 lists the program and F2 runs it. To change a line, go up to it with the arrows, type over it and press Enter. F4 has the keys that Precursor's keyboard lacks, and "Programs on this disk".

- **Words:** END STOP NEW RUN CONT CLR LIST, LET DIM DEF FN, IF THEN GOTO GOSUB RETURN ON FOR TO STEP NEXT, PRINT TAB SPC INPUT GET, READ DATA RESTORE REM, LOAD SAVE VERIFY OPEN CLOSE CMD PRINT# INPUT# GET#, POKE PEEK WAIT SYS USR, SGN INT ABS SQR RND SIN COS TAN ATN LOG EXP, LEN LEFT$ RIGHT$ MID$ CHR$ ASC STR$ VAL, FRE POS, AND OR NOT, and TI, TI$ and ST.
- **Files:** LOAD and SAVE without a device mean the disk, number 8. There is no tape. `LOAD "$",8` and then LIST show what is on it. `SAVE "@:NAME",8` replaces a file.
- **When something is wrong** the C64's screen has it in a few words, and the space below in a sentence.
- **Different from a C64's BASIC:** the words of the messages, the numbers that RND picks, and machine code that jumps into the middle of the ROM, which only works at the most used places (reading a number or a text after SYS, CHRGET, back to READY or to a running program). Times are close, not equal.

The six programs on the disk are in `core/programs/basic`. What you save is kept beside them.

## Learn BASIC

"Learn BASIC" on the menu is for somebody who has never seen a C64. It has thirty programs of two to ten lines, from "Your name" to a small driving game. Pick one, and it is listed on the C64's screen. The text below says what it does and what to do next: run it, stop it, type one line that changes it, run it again. For the first that takes less than a minute.

They are on a disk of their own, called LEARN, and what you SAVE goes there too. F4 and then n has the next program. They always use the app's BASIC, also if you have imported ROMs. The listings are in `core/programs/basic/learn.txt`.

## Games by others

Six games by other people come with the app, under "Games by others" on the menu. They are unchanged: the app has the files as their makers released them, packed. Thank you to all of them.

| Game | By | License | From |
|---|---|---|---|
| Gladsheim | troydtaylor | [MIT](core/games/gladsheim.LICENSE) | [github.com/troydtaylor/gladsheim](https://github.com/troydtaylor/gladsheim), v1.1, `GLADSHEIM` from `gladsheim-nomusic.d64` |
| Dreadcastle | Eric A. Norton | [MIT](core/games/dreadcastle.LICENSE) | [github.com/codeEbooks/Dreadcastle_C64](https://github.com/codeEbooks/Dreadcastle_C64), commit fba4346, `releases/dreadcastle-1.2.prg` |
| T-Rex 64 | Maciej Malecki | [MIT](core/games/trex.LICENSE) | [github.com/maciejmalecki/trex64](https://github.com/maciejmalecki/trex64), 1.0.2, `rex.prg` |
| Quattro | Jacopo Lorenzetti | [MIT](core/games/quattro.LICENSE) | [github.com/jlorenzetti/quattro](https://github.com/jlorenzetti/quattro), v0.1.0, `quattro-v0.1.0.prg` |
| 2048 | Martin Grap | [MIT](core/games/2048.LICENSE) | [github.com/rmsk2/c64_2048](https://github.com/rmsk2/c64_2048), 1.7, `T2048` from `t2048.d64` |
| A Day in the Life of a Teleporter | zeha/drwuro | [Unlicense](core/games/teleporter.LICENSE) | [github.com/drwuro/teleporter64](https://github.com/drwuro/teleporter64), 1.0, `teleporter64.prg` |

T-Rex 64 names Zuza Malecka, Ola Malecka and Maciej Malecki for its graphics, and Lasse Oorni for the routine that plays its music. The app shows makers and licenses too, on the last lines of the same menu.

SHA-256 of the files in `core/games`:

```
e5afa064926f48bf8b8f606fb9ba0d06e2158a69d8255881d761352295ea6a9d  gladsheim.prg
467c6288a57ed08b31174cbf354ab2836ca6deb30083a32d119a25ff3dd3633b  dreadcastle.prg
30bd400b7f9d8cd835d27019432bd1eb67e1b2a11016e49ed7bf4d1a63878733  trex.prg
2c22392097bc2ca949a93f1b966af5aacf93a0bdbd2146027c6afb1a602b44b9  quattro.prg
ea6989ff5f90aaf2bbc0f1bf0b949f51602c0f061df50fbb495caa7b67bbe84f  2048.prg
2a26452bd39dd2b6ce5cb0e932ecf666378c8f3411c66bbe1e290b60569466e6  teleporter.prg
```

The two disk images they came from: `gladsheim-nomusic.d64` 85332e61bd79413a9097a0bef7354ed8b5db3811ba1a21422f1a09c1d460ad3e, `t2048.d64` aac11bf049eaa6f81a03f89d385fe08a7b6dc1e8f1e4b09d4beb5be16fd59448.

Gladsheim saves its games to its disk (v, and l to load), and 2048 its best results when you answer n after a game. The app makes each a disk, and keeps what they save. The numbers in 2048 have an unusual zero: that is the game's own lettering. The arrows are the keys each game uses. After changing a file, run `cargo run --release --example pack` in `core`.

## Keys

Menu: Up and Down select, Enter starts, d deletes an imported program (press it twice), Backspace or F4 leaves the app. "Go on with ..." takes up the last program where you left it.

While a program runs:

| Key | Does |
|---|---|
| F4 | Pauses and opens the menu: rewind (r), look inside (i), draw (d), save this moment (s), go to a saved one (l), joystick, other C64 keys, speed, picture, resets, back to the programs |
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

## Looking inside

F4, then i, stops the program and shows what is inside. 1 to 7 turn the pages, i goes to the next. Space lets it run on with the page open, about three times a second drawn anew; the keys are the program's then, and F4 stops it again. Backspace goes back to the program.

| Page | What it shows | b stops when |
|---|---|---|
| 1 code | The registers and the next instructions. Up and Down mark one | the marked instruction is next |
| 2 beam | One picture as the chip draws it: 312 lines of 63 cycles. Black: a write to a chip (thin: sound and clocks). Gray: the processor waits for the picture chip. A short upright mark: an interrupt. On the right, the same lines of the picture. Left and Right go to the next line with writes | the beam gets to that line. t: an interrupt comes |
| 3 sprites | All eight shapes, where they are, and their registers in words. A line under a sprite: it is on | it changes. t: it touches something |
| 4 memory | All 64 KB, a dot for each byte that isn't 0. Large dots changed in the last second. The bytes at the mark as numbers and as signs of the font. s goes to the screen, c to the code | the byte changes |
| 5 sound | The three waves, as high as they are loud, their notes, envelopes and filter. x silences one, for you alone | it begins a note |
| 6 BASIC | The program, the variables and what they hold, and the C64's screen at the cursor | BASIC gets to that line |
| 7 stops | What it stops at, up to eight things. d takes one away | |

While it is stopped, Enter does one instruction (on the BASIC page one line of BASIC) and n runs to the end of the picture. On the code page Left undoes that. Stops stay when you leave the pages, and bring them back when something happens. A program with stops set is run one instruction at a time, which is slower: heavy ones may not reach full speed on a Precursor.

With your own ROMs, the BASIC page works on the same places in memory. That is untested, for want of a ROM.

## Drawing

F4, then d, opens the drawing screen. In the app's BASIC it has three pages, and F1 turns them. Backspace (F4 on the screen page) goes back, and what you drew goes into the program.

| Page | Keys |
|---|---|
| Sprites | 1 to 8 pick one. c changes the color, m switches between one color and three, n is the next of three pens, x writes a program that moves the sprite |
| Letters | g and then a key goes to that letter, comma and period to the one before and after, o brings back the old look |
| Both | Arrows move, Space sets or clears a dot, p draws while you move. w a s d push, f mirrors, v turns upside down, e empties, y copies, t puts the copy down, u undoes |
| Screen | Type. Enter opens all 256 signs, F3 puts down the last one from there again, F2 is the next color. Among the signs, F2 changes the background, F3 the border, e empties the screen, u undoes |

The drawings are ordinary BASIC. Line 0 sets memory aside and calls line 60001, which copies sprites to 14336 and letters to 12288, and prints the screen; `GOSUB 62000` prints it again. They find their DATA by a marker and put the DATA pointer back, so your own READ and DATA work as if they weren't there. Fetching takes a moment: 0.4 seconds for one sprite, 0.7 for all eight or for 64 letters, 1 to 2 for a screen. A short machine routine reads the numbers, because BASIC alone would need up to 11 seconds. Your program needs to leave line 0 and the lines from 60000 on alone, and has 10 KB together with its drawings and variables. All eight sprites, half the letters and a full screen take under 7 KB of that. The app says so when they don't fit, and keeps what you drew on the screen.

To show the first sprite: `POKE 53269,1`, then `POKE 53248,X` and `POKE 53249,Y` for its place. The page has the numbers for the others.

In other programs d opens the sprites that the picture chip shows at that moment, only their shapes. What you change is in the program's memory at once, and lasts until it loads or unpacks that shape again. A figure that moves has several shapes, and you change the one you see. With your own ROMs this is all that d does.

## Make a tune

"Make a tune" on the menu opens a tune that is already playing. A part has 32 steps, from top to bottom, for each of the three voices. The arrows go to a step, and the letters on the piano at the bottom write a note there and go on to the next. You hear the change when the music comes to it, or at once if it is stopped.

| Page | Keys |
|---|---|
| Notes | z to m and q to u are the piano. Space lets a note go, Backspace clears the step, Enter plays or stops this part, F2 the whole tune. Comma and period pick one of twelve sounds, i puts it on the note that is there, o and p change the octave, k and l go to the part before and after, f copies this part to an empty one, a undoes |
| Whole tune | F1 opens it. Name, speed, filter, and the order of up to 64 parts out of 16: comma and period change the part at the mark, m makes the tune longer, d takes a part away, r is where it goes on after the end, Enter opens the part |

F4 leaves, and if you changed something the tune is saved in the list of programs under its name. It is a `.prg` of 3 to 6 KB that shows its notes while it plays. In any of your tunes, F4 and then t opens the notes again. A chord is one voice that goes through its notes fifty times a second, as C64 music does it.

The program needs nothing of this app, so it should play on a real C64 too. That is untested.

## Going back

F4, then r, goes back in time while you hold the left arrow, and forward with the right one. A tap is a tenth of a second, Up and Down are five seconds, r goes further back. Enter or Space plays on from there, i looks inside at that moment, Backspace returns to now.

The past takes 448 KB of memory and holds only what changed. That is about a minute for most programs, less for those that change much (Plasma: a quarter of a minute). Starting a program or going to a saved moment begins a new past. If there isn't enough memory, the screen says so and everything else works.

Best scores and what is on the disk stay as they are. On the code page of Look inside, Left and Right take back single steps and do them again.

## What works

- **Processor:** all legal 6502 instructions and the undocumented ones with a known, stable result, decimal mode, page-crossing times, IRQ and NMI. An opcode that locks up a real C64 stops the program, and the screen says so.
- **Picture chip (VIC-II):** text, multicolor text, extended color, both bitmap modes, smooth scrolling both ways, 38 columns and 24 rows, the four memory banks, raster interrupts, badlines and sprites that take time from the processor. Eight sprites with multicolor, both expansions, priorities, use on several lines, and both kinds of collisions with their interrupts.
- **Timing inside a line:** a register that changes in the middle of a line counts from there on, in steps of 8 pixels. When the chip fetches a row or sprites the processor finishes its writes and waits at its first read. That is enough for borders opened at the sides, the top and the bottom, for FLI pictures, for rows that are put off or asked for late, and for sprites used on line after line.
- **Timers and ports (both CIAs):** timers once, repeating and chained, time of day clock with alarm, keyboard, both joysticks, NMI from the second chip and RESTORE.
- **Sound chip (SID):** three voices with triangle, saw, pulse and noise, mixed waves (worked out, not measured from a chip), ring modulation, sync, envelopes with the chip's own curve, and the filter: low, band and high pass with resonance. 8000 samples a second, one channel, from a model that runs four times as fast. Oscillator 3 and envelope 3 can be read. Paddles and the external input can't.
- **Files:** `.prg`, `.p00`, `.t64` and `.d64` (35 or 40 tracks), with a list to pick from. LOAD and SAVE of a program through the KERNAL work with device 8, including `"*"`, patterns and `"$"`. What a program saves is kept beside the disk image, never in it.
- **Nine saved moments** for each program, each with a small picture, and one more that is written whenever you leave, also when another app comes to the front. A saved moment is replaced only when the new one is safely stored.
- **As fast as it can:** for waiting out slow parts.
- **Two resets:** one that keeps the memory, and one that starts the program again.

## Sound

Out of the loudspeaker, or the headphones if they are plugged in, as loud as Xous is set. "Sound" in the pause menu is off, quiet, normal or loud. Whatever a program does, it stays below a fixed level, and it fades in and out over 32 ms, so nothing starts with a bang. It is silent while the pause menu is open, while another app is in front, and in "As fast as it can".

Under the picture are the three voices (how loud, which note, what shape) and the eight sprites. The pause menu hides them.

## The picture

The whole 320x200 picture is shown with some of its border. When a program opens the border, 24 more lines appear above and below (not when it is twice as tall). It is shown one C64 pixel to one Precursor pixel, or twice as tall. Sixteen colors become black and white by brightness, in one of three styles: lines, dots, or no grays. Each built-in program starts with the style that suits it, until you pick one. Text keeps its contrast: dark backgrounds are black, letters are solid, and when two colors next to each other would look the same, one of them gives way.

**A program that flashes is dampened.** If more than a quarter of the picture swings between light and dark more than three times a second, the last calm picture stays until it is over, and after that the picture changes once a second at most for two seconds. The program goes on meanwhile. The programs here never set it off in the tests. "Flashing" in the pause menu switches it off. It lowers the risk and doesn't replace care, if flashing light can harm you.

## Speed

Measured with 0.8.0 to 0.10.0 on an emulated Precursor at 100 MHz, over ten seconds with sound:

| | New pictures a second | Processor used |
|---|---|---|
| Tune box | 16 | 80% |
| Lamplighter | 15 | 80% |
| Rooftops | 13 | 88% |
| BASIC, filling the screen with letters | 13 | 73% |
| Swarm | 10 | 91% |
| Plasma | 10 | 93% |
| Party | 8 | 94% |
| No edges | 5 | 96% |
| Raster show | 4 | 98% |

Up to 0.7.0 this table said more, up to 18. It counted how often the display was refreshed, and one new picture can take two refreshes. Now it counts pictures. Counted the same way, 0.7.0 showed 3.3 a second in No edges and 11 in Swarm.

The machine itself ran at the full 50 pictures a second, and the sound had no gaps. When a best score is stored, everything stands still for about a second. When there isn't time to show every picture, some are left out, spread evenly: in Raster show up to 0.4 seconds pass between two. Working out a picture takes 4 ms at the prompt, 7 to 10 in most programs and 14 in No edges, of the 20 there are, sound included. The rest goes into painting, 10 to 90 ms for a picture. Keeping the past takes about 4% of the processor.

The emulated processor has a perfect cache, so a real device will be slower.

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

PDDB dictionaries `c64.games` and `c64.roms`. Beside the imported files, `c64.games` holds keys that begin with `_`: best scores (`_best.`), saved moments (`_state`, their pictures `_pic`, `_auto`, `_last`), what programs saved to disks (`_disk.`) and settings (`_setup.`, `_look`). Deleting an imported program deletes its keys too.

The storage can't be asked how full it is, and when it runs out of prepared space it stops everything to ask for the names of hidden bases. So the app counts the files that it can see, uses up to 3 MB (1.2 MB on the small storage of an emulator), and refuses an import that doesn't fit before writing any of it. Files in a basis that isn't open can't be counted. An import that the power goes out on is deleted at the next start.

## Limitations

- The filter is even and clean. On real chips it bends the sound, and no two are the same. Samples played through the volume register come out, but dull.
- Changes in the middle of a line show in steps of 8 pixels, where a C64 has some of them on the exact pixel. A sprite moved while it is being drawn, and one whose height is changed then, can look different. A timer starts two cycles earlier than on a C64. The tests follow the documentation of the chips. Demos by others haven't been tried, and nothing was compared with a real C64.
- Disks work through the KERNAL only: LOAD, SAVE, and without ROMs also OPEN, reading, writing and closing files, and deleting them through channel 15. There is no disk drive processor and no serial bus, so fast loaders and copy protection do not work. With your own ROMs, OPEN does not reach the disk.
- No tape signal (`.tap`), no cartridges, no memory expansion, no NTSC machine (a few American games need one and stop on this one), no paddles or mouse.
- Without your ROMs there is our own BASIC (see above) and a small stand-in for the most used KERNAL routines. A file that a program has open isn't part of a saved place.
- LOAD and SAVE with a real KERNAL were tested only with a stand-in made for the tests, because no Commodore ROM was at hand. The same goes for commercial games: none has been tried.
- Not tested on a real device.

## Testing

`cd core && cargo test` runs the tests: every instruction and its time, the chips, timers and collisions, all picture modes, disk and tape images, saved states, and the built-in programs, which are played by the tests. The thirty programs to learn from are run, changed as they say, and run again. Each game by others is started and played for a moment, and all programs are watched for flashing. Broken files, damaged saved places and random programs are thrown at it by the thousand, and must never stop it. Importing is tested over real local connections: right, wrong and missing codes, dropped connections, files that are too big. The Klaus Dormann functional test is not included and has not been run here. To run it: `KLAUS_6502_BIN=/path/6502_functional_test.bin cargo test -- --ignored`.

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
core/src/tones.rs, paint.rs                          16 colors to one bit, and few rectangles
core/src/state.rs, lz.rs, vault.rs                   saved places, packed and stored safely
core/src/sound.rs, src/sound.rs                      from the sound chip to samples, and to the loudspeaker
core/src/inside.rs, pages.rs, watch.rs               looking inside: words, pages, what to stop at
core/src/art.rs, easel.rs                            drawings as BASIC lines, and the screen to draw on
core/src/maker.rs, core/programs/tune.s              the tune screen, and the program that a tune becomes
core/src/past.rs, tape.rs                            going back: the whole machine, and only what changed
core/src/pace.rs                                     how much time is due
core/src/rom_stub.rs                                 original stand-in font and start screen
core/src/basic/, core/programs/basic/                the BASIC: words, numbers, memory, messages; its disks and lessons
core/src/programs.rs, core/programs/                 the built-in programs, their source and assembler
core/src/files.rs, calm.rs                          files opened by programs, no flashing
core/games/                                          the games by others with their licenses
core/src/xfer.rs, room.rs                            receiving a file with a code, how much may be stored
src/main.rs, app.rs, import.rs, space.rs             GAM shell, screens, import thread, storage count
capture.py                                           Renode capture sequence (not yet run)
```

## Author

Tyler Colby, [Colby's Data Movers, LLC](https://colbysdatamovers.com). Licensed under the Apache License, Version 2.0 (see [LICENSE](LICENSE)). The wild wood (`core/programs/wildwood.prg`) belongs to 7 Bridges Records and is not covered by that license: see [its own notice](core/programs/wildwood.LICENSE).
