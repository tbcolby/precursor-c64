# Changes

## 0.11.0: The wild wood

- **A walk through the woods, and it is first on the menu.** A record shop, 7 Bridges Records, made you an offer. Is it really from them? The C64 finds out with a signature check that a quantum computer couldn't fool, 2,396 hashes long, and shows it as seven bridges to cross. At the end of an honest offer stands the shop, and you can go in and choose what to sell. Fake the offer with t, walk again, and there is no shop.
- At a C64's own speed the walk takes over two minutes. **f walks faster:** as fast as the Precursor can go.
- **Dark figures before a bright sky stay dark** when the sky is drawn with letters.
- Places saved with 0.1.0 to 0.10.0 open.

## 0.10.0: Learn BASIC

- **Your first program in a minute.** "Learn BASIC" is on the menu for people who have never seen a C64. Run a program of two lines, stop it, type one line that the screen gives you, and it says your name.
- **Thirty short programs** to run, change and learn from: loops, dice, a maze in one line, a clock, secret writing, primes, tunes and drums, sprites, and a small driving game. Each says what it shows and one line to change, and the text below the picture always has the next step. F4, then n, goes on to the next.
- They are on a disk of their own, where you can SAVE yours. The six programs of "BASIC" are where they were.
- **Raster show is lighter:** its balls are plain, so they are painted quicker.
- Places saved with 0.1.0 to 0.9.0 open.

## 0.9.0: Two games and a party

- **Skates.** Catch all the stars on the ice. You slide until something is in the way, so think first. Thirty levels, from four moves to twenty-two. Each says in how few moves it can be done, and that is true: a program looked at every shorter way. Space takes a move back, as many as you like.
- **Lamplighter.** Walk the town at dusk and light every lamp. Gusts of wind go about and blow them out, and you too if they catch you. Five towns, and more wind every night.
- **Party.** A demo to show to friends: eight balls that turn from a cube into a heart, a ring and a wave, two dancers who keep time with the tune, and letters a third of the screen high. Type a name, and they say it.
- **Fixed:** Snake began faster than it should, its tune ran away with it, and each apple could trip the tune.
- Places saved with 0.1.0 to 0.8.0 open.

## 0.8.0: Make a tune

- **Write music for the C64's three voices, and hear it while you write.** "Make a tune" on the menu begins with a tune that plays. Change a note and it is in the music the next time round. There are twelve sounds, from a bass to a snare drum, 16 parts of 32 steps, and a piano on the screen with the letter of each key.
- **Your tune becomes a program.** Leave with F4, and it is in the list under its name. It plays by itself and shows its notes as it goes. F4, then t, opens it again.
- **Flashing:** a program that swings more than a quarter of the picture between light and dark more than three times a second is dampened, and what moves in it can still be seen moving. You can switch that off in the pause menu.
- **Drawings load quicker.** On RUN, eight sprites take 0.7 seconds instead of 5.6, and 64 letters 0.7 instead of 11. Programs with drawings from 0.7.0 still open, and get the quick way when you draw in them again.
- **No edges is lighter,** and moves better for it: 5 new pictures a second instead of 3.3 on an emulated Precursor, never more than a quarter of a second apart. It has four rows of sprites instead of five and opens the border only where one can pass. Its scroll text says so.
- **Fixed:** going one picture or step back showed the picture of the moment after it. Now each moment has its own picture, also when you rewind.
- **Corrected:** the pictures a second in the README and in the notes below, up to 0.7.0, were refreshes of the display, and one picture can take two. The README counts new pictures now.
- Places saved with 0.1.0 to 0.7.0 open.

## 0.7.0: Draw your own

- **Draw sprites, letters and a screen, and your BASIC program has them.** F4, then d. When you are done, the drawings are lines of the program: line 0 fetches them, and they lie from line 60000 on, in plain BASIC that you can list and read. SAVE keeps them with it. If the program was running, it starts again with them.
- **Sprites:** eight, in one color or three, on a grid with each dot large. Draw while you move, push, mirror, turn over, copy, and undo as far back as you like. On the right are all eight in their real size.
- **Letters:** all 128, with the new look side by side as a pattern.
- **Screens:** type on it, or pick from all 256 signs. The background, the border and 16 colors.
- **x writes a small program** that moves your sprite with the arrows, if you have none yet.
- **Change the sprites of a game while it runs.** In the games and in programs you import, d opens the shapes that are on the screen at that moment, and the game goes on with yours. They are as before when you start it again.
- Words are in American spelling now, in the app, on the C64's screen and here.
- Places saved with 0.1.0 to 0.6.0 open.

## 0.6.0: Rewind

- **Go back in time.** F4, then r. Hold the left arrow and the program runs backwards, picture by picture, up to about a minute. Enter plays on from there, as if what came after had never been. Backspace goes back to now.
- **It is exact.** The whole machine is kept ten times a second, down to the cycle. Played on without a key, a program does precisely what it did the first time. The tests check that for every picture.
- **Undo a single step.** On the code page of Look inside, Left takes back the last instruction or picture, and Right does it again.
- **Saved moments with pictures.** Nine for each program instead of four, each with a small picture and its time. 1 to 9 pick one, d deletes one. In the pause menu, s saves and l goes to one.
- Best scores stay when you go back, and what a program wrote to its disk stays there.
- Fixed: going to a moment from before your best score could store the older, lower one over it.
- **What it costs:** about 4% of the processor and 0.6 MB of memory while a program runs. On an emulated Precursor No edges shows 6.6 pictures a second instead of 8, Swarm 18 instead of 19, Rooftops 16 instead of 17. The sound still has no gaps.
- Places saved with 0.1.0 to 0.5.0 open. They have no picture until you save there again.

## 0.5.0: Look inside

- **Stop a program and see what the chips do.** F4, then i. Seven pages, 1 to 7, and all of them can stay open while the program runs on.
- **Beam:** all 312 lines of the picture, each as long as its 63 cycles, with every write to a chip where it happened, every wait and every interrupt, next to the picture that came of it. This is where you see how the sea in No edges gets past the edges.
- **Sprites, sound, memory:** the eight shapes and where they are; the three waves with their notes and envelopes, each of which you can silence; and all 64 KB at once, where bytes that change stand out.
- **BASIC, line by line:** the program with the line that comes next, the variables with what they hold, and the screen at the cursor. Enter does one line.
- **Code:** registers and instructions, one step or one picture at a time.
- **It stops when something happens:** an instruction is reached, a byte changes, the beam gets to a line, an interrupt comes, a sprite moves or touches something, a voice begins a note, or BASIC gets to a line. Then it says which instruction did it.
- Looking on doesn't change what a program does. The tests compare every picture with and without.
- **Quicker.** On an emulated Precursor No edges shows 8 pictures a second instead of 3, Swarm 19 instead of 12, and all of them leave the processor more time. The programs and the sound keep their full speed, as before. The README has the numbers.

## 0.4.0: Exact enough

- **Cycle by cycle where it matters.** The machine worked line by line. Now a color, a mode or a scroll value that changes in the middle of a line changes right there, 8 pixels at a time, and the processor waits for the picture chip in the same cycle as on a C64: it can finish its writes, and stops at the first read. Interrupts are noticed at the right instruction.
- **Open borders.** A program that opens the border, at the sides or at the top and bottom, has it open, with sprites in it. The picture then has 48 more lines.
- **The well-known tricks work:** a new row of colors on every line (FLI, with its three bad cells at the left), rows put off or asked for late, which moves the screen sideways, and sprites used again on the next line.
- **No edges:** a sunset at sea that goes on past the edges of the picture, in 210 lines of code counted to the cycle. Eight sprites, five times each. Space puts the border back.
- A border in the color of the background is now painted like it, so it can't be seen.
- All this costs work: a picture takes about a third longer to work out than in 0.3.0, and No edges nearly three times as long as Rooftops, measured on a computer. Not measured on a Precursor, where No edges may drop pictures.
- Tested against how the chips are documented, and with our own programs. Demos by others haven't been tried.
- Still not exact: colors change in steps of 8 pixels, a timer starts two cycles early, and a sprite that is moved while it is being drawn can look different.
- The bars of the raster show now change before the picture begins. Where they did showed as soon as the machine was exact.
- Places saved with 0.1.0 to 0.3.0 open.

## 0.3.0: A BASIC of our own

- **The machine says READY, without anybody's ROM.** This BASIC was written from scratch, from how the language is documented to behave. Type a program, run it, stop it, change it, save it.
- **The whole language:** numbers and texts, arrays, loops, subroutines, functions of your own, READ and DATA, INPUT and GET, files on the disk, PEEK, POKE, WAIT, SYS and USR. Words can be shortened as usual, `?` is PRINT. Programs lie in memory as documented, so BASIC programs written for the C64 run and look after themselves as they are used to.
- **An editor on the screen:** go up with the arrows, change a line where it stands, press Enter. A line can have two rows, and in quotes the cursor keys and colors are written down for later.
- **It says what is wrong.** "DIVIDED BY ZERO IN 40" on the C64's screen, and under it, in a sentence, what that means and what to do.
- **F1 lists and F2 runs** at READY, ` stops.
- **A disk with six short programs** to read and change: Guess, Waves, Piano, Ball, Tiles and Lander. What you save is on it the next time.
- BASIC programs that you import run now. They were refused before.
- About as fast as a C64: a thousand empty rounds of a loop take about a second. A running program is in a saved place like any other, down to the round of the loop.
- RND gives other numbers than a C64 does, and the messages are in our own words, so a program that depends on either will notice.
- Your own BASIC and KERNAL ROMs still take over if you import them.
- Places saved with 0.1.0 and 0.2.0 open.

## 0.2.0: You can hear it

- **The sound chip plays.** All three voices, the four waves and the ways they mix, ring and sync, and the filter, out of the loudspeaker or the headphones. "Sound" in the pause menu is off, quiet, normal or loud, and is remembered. A limiter keeps every program below a fixed level, and sound comes and goes softly.
- **Tune box:** seven tunes written for this app, and a piano that shows what the three voices play. 1 to 7 pick a tune, Space the next.
- **Our own programs have music and effects.** Rooftops runs to a tune, Swarm marches faster as it thins out, Maze plays the dice that draw it, and every drop in Rain that lands is a note.
- **And colors.** They were white on black, now they use the C64's sixteen. Precursor can't show them, so there they look as crisp as before, but the picture for the web page does.
- **Voices and sprites, live, under the picture:** how loud each voice is, its note and its shape, and which of the eight sprites are on. The pause menu hides them.
- Maze draws more slowly, so that you can watch it.
- For whoever shows the machine from outside: a shelf of programs, the picture in color, the sound, what every chip is doing, and pause, go, one step, one frame. A machine that is held stays held when the page is painted again.
- Fixed: a bitmap picture was not black between its lines when the chip rests, as it is on a C64.
- Sound costs about a quarter more work than the pictures and the processor alone, measured on a computer. Not measured on a Precursor.
- Places saved with 0.1.0 open. The programs in them go on as they were then, without the new sounds.

## 0.1.0: A C64

- Sprites, raster interrupts, all picture modes, joysticks, disk images, saved places, seven programs and six games by others.
