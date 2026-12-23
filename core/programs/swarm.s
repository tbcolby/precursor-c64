; SWARM: thirty at a time, from eight sprites.
;
; Six sprites are used again in each of five rows by a raster interrupt. The
; seventh is the ship and the eighth a diver. Shots and bombs are two letters
; each, whose shapes are drawn anew in every frame, so they move by pixels.

zframe = $10
zseen  = $11
zmode  = $12        ; 0 title, 1 playing, 2 hit, 3 between waves
ztimer = $13
zlev   = $14
zlives = $15
zship  = $16        ; X, half
zfire  = $17
zx     = $18        ; the swarm: its left edge, and row 0's line
zy     = $19
zdir   = $1a
zstep  = $1b        ; frames until the next step
zleft  = $1c        ; how many are left
zanim  = $1d
zrow   = $1e        ; row being shown (interrupt)
zptr   = $1f        ; pointer
zsd    = $21
zse    = $22
zrx    = $23
zt     = $24
zt2    = $25
zi     = $26
zc     = $27
zr     = $28
zdive  = $29        ; 0 none, 1 flying, 2 bursting
zdx    = $2a        ; X, half
zdy    = $2b
zdv    = $2c
zboom  = $2d        ; frames
zspeed = $2e
zoff   = $2f
zdat   = $30        ; pointer
; five bullets: 0 is ours, 1 to 4 are theirs
bx     = $40        ; X, half
by     = $48        ; line, from the top of the screen; 255: none
bcol   = $50        ; where it was drawn
brow   = $58
zlines = $60        ; line of each row, kept by the game for the interrupt
zmask  = $68        ; sprites to show in each row
best   = $02a8
score  = $02b0
alive  = $0340      ; 30: 0 gone, 1 to 3 its kind, 128+ bursting for so long
nptr   = $0360      ; 30 sprite pointers, for the interrupt

 sei
 cld
 ldx #$ff
 txs
 lda #$7f
 sta $dc0d
 sta $dd0d
 lda $dc0d
 lda $dd0d
 lda #0
 sta $d011
 sta $d015
 sta $d020
 sta $d021
 lda $d012
 ora #1
 sta zsd
 lda #$3b
 sta zse
 lda #$33
 sta $01
 ldx #0
c1: lda $d000,x
 sta $2000,x
 lda $d100,x
 sta $2100,x
 lda tiles,x
 sta $2200,x
 inx
 bne c1
 lda #$35
 sta $01
 lda #<irq
 sta $fffe
 lda #>irq
 sta $ffff
 lda #<nmi
 sta $fffa
 lda #>nmi
 sta $fffb
 lda #$18
 sta $d018
 lda #8
 sta $d016
 lda #0
 sta $d010
 sta $d017
 sta $d01b
 sta $d01c
 sta $d01d
 ldx #7
 lda #1
c3: sta $d027,x
 dex
 bpl c3
 lda #10
 sta $d02e
 lda #15
 sta $d418
 ldx #0
c2: lda #7
 sta $d800,x
 sta $d900,x
 sta $da00,x
 sta $db00,x
 inx
 bne c2
 lda #$ff
 sta $dc02
 sta $dc00
 lda #0
 sta $dc03
 sta zframe
 sta zseen
 sta zmode
 sta zrow
 jsr newgame
 jsr place
 jsr words
 lda #1
 sta $d01a
 lda #250
 sta $d012
 lda #$1b
 sta $d011
 lda #$ff
 sta $d019
 cli

frame: lda zframe
 cmp zseen
 beq frame
 sta zseen
 jsr rnd
 ldx zmode
 beq title
 dex
 beq playing
 dex
 beq hit
 dec ztimer          ; between waves
 bne f2
 inc zlev
 jsr wave
 lda #1
 sta zmode
f2: jsr ship
 jsr bullets
 jsr place
 jmp frame

title: lda zframe
 and #15
 bne t0
 inc zanim
t0: jsr place
 lda $dc00
 and #$10
 beq t1
 jsr anykey
 jne frame
t1: jsr newgame
 lda #1
 sta zmode
 sta zfire
 jmp frame

playing: jsr ship
 jsr shoot
 jsr march
 jsr diver
 jsr drop
 jsr bullets
 jsr strikes
 jsr place
 lda zleft
 jne frame
 lda zdive
 jne frame
 lda #3
 sta zmode
 lda #70
 sta ztimer
 ldx #<tnext
 ldy #>tnext
 jsr say
 jmp frame

hit: jsr bullets
 jsr place
 dec ztimer
 jne frame
 dec zlives
 jsr panel
 lda zlives
 beq over
 lda #86
 sta zship
 ldx #4
 lda #255
h9: sta by,x
 dex
 bpl h9
 jsr bullets
 lda #1
 sta zmode
 jmp frame

over: jsr better
 jsr panel
 ldx #<tover
 ldy #>tover
 lda zt
 beq o1
 lda #fxbest
 jsr effect
 ldx #<tbest
 ldy #>tbest
o1: jsr say
 ldx #<tkey
 ldy #>tkey
 jsr say2
 lda #50
 sta ztimer
o2: jsr wait
 dec ztimer
 bne o2
o3: jsr wait
 jsr rnd
 lda $dc00
 and #$10
 beq o4
 jsr anykey
 bne o3
o4: jsr newgame
 lda #1
 sta zmode
 sta zfire
 jmp frame

wait: lda zframe
w1: cmp zframe
 beq w1
 lda zframe
 sta zseen
 rts

; ---- setting up ----

newgame: ldx #4
 lda #0
g1: sta score,x
 dex
 bpl g1
 sta zlev
 lda #3
 sta zlives
 lda #86
 sta zship
wave: lda #fxwave
 jsr effect
 ldx #0            ; stars, and an empty screen
g2: ldy stars,x
 tya
 sta $0400,x
 lda starco-32,y
 sta $d800,x
 ldy stars+100,x
 tya
 sta $0500,x
 lda starco-32,y
 sta $d900,x
 ldy stars+37,x
 tya
 sta $0600,x
 lda starco-32,y
 sta $da00,x
 ldy stars+80,x
 tya
 sta $06e8,x
 lda starco-32,y
 sta $dae8,x
 inx
 bne g2
 ldx #29
g3: lda kinds,x
 sta alive,x
 dex
 bpl g3
 lda #30
 sta zleft
 lda #50
 sta zx
 lda zlev            ; lower down from wave to wave
 cmp #6
 bcc g4
 lda #6
g4: asl
 asl
 clc
 adc #66
 sta zy
 lda #1
 sta zdir
 sta zstep
 lda #0
 sta zdive
 sta zanim
 ldx zlev
 cpx #9
 bcc g5
 ldx #9
g5: lda haste,x
 sta zspeed
 jsr quiet
 jmp panel

quiet: ldx #4          ; no bullets
q1: lda #255
 sta by,x
 sta brow,x
 dex
 bpl q1
 rts

; ---- the ship ----

ship: lda $dc00
 eor #$ff
 sta zt
 and #4
 beq s1
 lda zship
 cmp #14
 bcc s1
 sbc #1
 sta zship
s1: lda zt
 and #8
 beq s2
 lda zship
 cmp #158
 bcs s2
 adc #1
 sta zship
s2: rts

shoot: lda zt
 and #16
 beq s3
 lda by
 cmp #255
 bne s3
 lda zship
 clc
 adc #5
 sta bx
 lda #fxshot
 jsr effect
 lda #170
 sta by
s3: rts

; ---- the swarm ----

march: lda zboom
 beq m0
 dec zboom
m0: ldx #29             ; those that burst go away after a while
m1: lda alive,x
 bpl m2
 sec
 sbc #1
 bmi m3
 lda #0
m3: sta alive,x
m2: dex
 bpl m1
 dec zstep
 bne m9
 lda zleft           ; the fewer, the quicker
 lsr
 lsr
 clc
 adc zspeed
 lsr
 clc
 adc #1
 sta zstep
 inc zanim
 lda zanim
 and #3
 clc
 adc #fxmarch1
 jsr effect
 jsr extent
 lda zdir
 bmi m5
 lda zx
 clc
 adc zt2             ; right edge of the last column in use
 cmp #160
 bcs m6
 lda zx
 adc #2
 sta zx
 rts
m5: lda zx
 clc
 adc zt
 cmp #14
 bcc m7
 lda zx
 sbc #2
 sta zx
 rts
m6: lda #255
 bne m8
m7: lda #1
m8: sta zdir
 lda zy              ; down at the edge, but not onto the ship
 clc
 adc zoff
 cmp #196
 bcs m9
 lda zy
 adc #6
 sta zy
m9: rts

; zt, zt2: how far the first and last column in use are from the left, half.
; zoff: how far down the lowest row is.
extent: lda #255
 sta zt
 lda #0
 sta zt2
 sta zoff
 ldx #29
e1: lda alive,x
 beq e3
 ldy col,x
 lda colx,y
 cmp zt
 bcs e2
 sta zt
e2: cmp zt2
 bcc e4
 sta zt2
e4: ldy row,x
 lda rowy,y
 cmp zoff
 bcc e3
 sta zoff
e3: dex
 bpl e1
 rts

; Tables for the interrupt: lines, pointers and masks of the five rows.
place: ldx #4
p1: lda rowy,x
 clc
 adc zy
 sta zlines,x
 lda #0
 sta zmask,x
 dex
 bpl p1
 ldx #29
p2: lda alive,x
 beq p4
 bmi p3
 asl                 ; kind: two pictures each
 sta zt
 lda zanim
 and #1
 ora zt
 clc
 adc #$9e
 bne p5
p3: lda #$a7
p5: sta nptr,x
 ldy col,x
 lda bits,y
 ldy row,x
 ora zmask,y
 sta zmask,y
p4: dex
 bpl p2
 rts

; ---- one of them dives ----

diver: lda zdive
 beq d1
 cmp #2
 bcs d5
 lda zdy
 clc
 adc zdv
 sta zdy
 cmp #240
 bcs d4
 lda zframe          ; towards the ship, not too sharply
 and #1
 beq d3
 lda zdx
 cmp zship
 beq d3
 bcc d2
 dec zdx
 rts
d2: inc zdx
d3: rts
d4: lda #0
 sta zdive
 rts
d5: inc zdive
 lda zdive
 cmp #16
 bcs d4
 rts
d1: lda zlev
 beq d3
 jsr rnd
 cmp #5
 bcs d3
 jsr rnd             ; who?
 and #31
 cmp #30
 bcs d3
 tax
 lda alive,x
 beq d3
 bmi d3
 lda #0
 sta alive,x
 dec zleft
 jsr where
 lda zt
 sta zdx
 lda zt2
 sta zdy
 lda #1
 sta zdive
 lda #fxdive
 jsr effect
 lda #2
 ldy zlev
 cpy #5
 bcc d6
 lda #3
d6: sta zdv
 rts

where: ldy col,x       ; zt, zt2: place of number X
 lda colx,y
 clc
 adc zx
 sta zt
 ldy row,x
 lda rowy,y
 clc
 adc zy
 sta zt2
 rts

; ---- bombs ----

drop: jsr rnd
 sta zt
 lda zlev
 asl
 clc
 adc #7
 cmp #30
 bcc r0
 lda #30
r0: cmp zt
 bcc r9
 ldx #1
r1: lda by,x
 cmp #255
 beq r2
 inx
 cpx #5
 bne r1
 rts
r2: stx zi
 jsr rnd
 and #31
 cmp #30
 bcs r9
 tax
 lda alive,x
 beq r9
 bmi r9
 jsr where
 lda zt2
 sec
 sbc #30             ; sprite line to screen line, below its middle
 ldx zi
 sta by,x
 lda zt
 clc
 adc #5
 sta bx,x
r9: rts

; Move the bullets and draw them: a letter pair each, with fresh shapes.
bullets: ldx #4
b1: stx zi
 lda brow,x
 cmp #255
 beq b2
 jsr rub
b2: ldx zi
 lda by,x
 cmp #255
 beq b9
 cpx #0
 bne b3
 sec                 ; ours goes up
 sbc #7
 bcs b4
 bcc b5
b3: clc
 adc #3
 cmp #190
 bcc b4
b5: lda #255
 sta by,x
 sta brow,x
 bne b9
b4: sta by,x
 sec
 sbc #8
 bcc b5              ; not over the score
 lda by,x
 lsr
 lsr
 lsr
 sta brow,x
 lda bx,x            ; half pixels of the screen: letter, and place in it
 sec
 sbc #12
 lsr
 lsr
 sta bcol,x
 lda bx,x
 and #3
 tay
 lda dots,y
 sta zt
 jsr shape
 jsr stamp
b9: ldx zi
 dex
 bpl b1
 rts

shape: ldx zi          ; seven lines of zt in the letter pair of bullet zi
 lda shapes,x
 sta zdat
 lda #$22
 sta zdat+1
 lda #0
 ldy #15
h1: sta (zdat),y
 dey
 bpl h1
 lda by,x
 and #7
 tay
 ldx #7
 lda zt
h2: sta (zdat),y
 iny
 dex
 bne h2
 rts

cell: ldx zi           ; zptr: where bullet zi's upper letter is
 ldy brow,x
 lda rowl,y
 clc
 adc bcol,x
 sta zptr
 lda rowh,y
 adc #0
 sta zptr+1
 rts
stamp: jsr cell
 txa
 asl
 clc
 adc #$50
 ldy #0
 sta (zptr),y
 clc
 adc #1
 ldy #40
 sta (zptr),y
 rts
rub: jsr cell
 lda #32
 ldy #0
 sta (zptr),y
 ldy #40
 sta (zptr),y
 rts

; ---- who hits whom ----

strikes: lda by
 cmp #255
 bne k0
 jmp k5
k0: lda zdive         ; our shot and the diver
 cmp #1
 bne k1
 lda bx
 sec
 sbc zdx
 cmp #12
 bcs k1
 lda by
 clc
 adc #52
 sec
 sbc zdy
 cmp #20
 bcs k1
 lda #fxburst
 jsr effect
 lda #2
 sta zdive
 jsr spent
 lda #5
 ldx #2
 jsr add
 ldx #29             ; the last one? then the wave is over
 jmp k5
k1: lda bx             ; which column of the swarm?
 sec
 sbc zx
 bcc k5
 ldy #0
k2: cmp #12
 bcc k3
 sbc #17
 bcc k5
 iny
 cpy #6
 bne k2
 beq k5
k3: sty zc
 lda by              ; and which row?
 clc
 adc #52
 sec
 sbc zy
 bcc k5
 ldy #0
k4: cmp #18
 bcc k6
 sbc #23
 bcc k5
 iny
 cpy #5
 bne k4
 beq k5
k6: tya
 asl
 sta zr
 asl
 clc
 adc zr
 adc zc
 tax
 lda alive,x
 beq k5
 bmi k5
 pha
 lda #$8a
 sta alive,x
 dec zleft
 jsr spent
 lda #fxburst
 jsr effect
 pla                 ; ten points, and ten more for the upper kinds
 ldx #3
 jsr add
k5: ldx #4             ; bombs and the ship
k7: lda by,x
 cmp #164
 bcc k8
 cmp #186
 bcs k8
 lda bx,x
 sec
 sbc zship
 cmp #12
 bcs k8
 bcc k10
k8: dex
 bne k7
 lda zdive           ; the diver and the ship
 cmp #1
 bne k9
 lda zdy
 cmp #206
 bcc k9
 cmp #238
 bcs k9
 lda zdx
 sec
 sbc zship
 clc
 adc #9
 cmp #19
 bcs k9
 lda #2
 sta zdive
k10: lda #fxlost
 jsr effect
 lda #2
 sta zmode
 lda #60
 sta ztimer
k9: rts

spent: lda #255
 sta by
 rts

; ---- score and words ----

panel: ldx #4
n1: lda score,x
 clc
 adc #$30
 sta $0406,x
 lda best,x
 clc
 adc #$30
 sta $0422,x
 dex
 bpl n1
 ldx #4
n0: lda tscore,x
 sta $0400,x
 lda tbst,x
 sta $041c,x
 dex
 bpl n0
 ldx #3
n2: lda #32
 cpx zlives
 bcs n3
 lda #64
n3: sta $0412,x
 dex
 bpl n2
 rts

add: clc
 adc score,x
 cmp #10
 bcc a1
 sbc #10
 sta score,x
 lda #1
 dex
 bpl add
 jmp panel
a1: sta score,x
 jmp panel

better: ldx #0
 stx zt
y1: lda score,x
 cmp best,x
 bcc y3
 bne y2
 inx
 cpx #5
 bne y1
 rts
y2: inc zt
 ldx #4
y4: lda score,x
 sta best,x
 dex
 bpl y4
y3: rts

words: ldx #<tname
 ldy #>tname
 jsr say
 ldx #<tkey
 ldy #>tkey
say2: lda #$00         ; row 19, below the swarm
 sta zptr
 lda #$07
 bne sy
say: lda #$b0          ; row 17
 sta zptr
 lda #$06
sy: sta zptr+1
 stx zdat
 sty zdat+1
 ldy #23
sx: lda (zdat),y
 sta (zptr),y
 dey
 bpl sx
 rts

anykey: lda #0
 sta $dc00
 lda $dc01
 ldx #$ff
 stx $dc00
 cmp #$ff
 bne j1
 lda #1
 rts
j1: lda #0
 rts

rnd: stx zrx
 ldx #8
 lda zsd
x1: asl
 rol zse
 bcc x2
 eor #$2d
x2: dex
 bne x1
 sta zsd
 ldx zrx
 rts

; ---- the interrupt: once for each row, and once at the bottom ----

irq: pha
 txa
 pha
 tya
 pha
 ldx zrow
 cpx #5
 bcs bottom
 lda zlines,x        ; row X: the six sprites go on its line
 sta $d001
 sta $d003
 sta $d005
 sta $d007
 sta $d009
 sta $d00b
 lda $d015
 and #$c0
 ora zmask,x
 sta $d015
 lda rowco,x         ; and each row has its colour
 sta $d027
 sta $d028
 sta $d029
 sta $d02a
 sta $d02b
 sta $d02c
 ldy six,x
 lda nptr,y
 sta $07f8
 lda nptr+1,y
 sta $07f9
 lda nptr+2,y
 sta $07fa
 lda nptr+3,y
 sta $07fb
 lda nptr+4,y
 sta $07fc
 lda nptr+5,y
 sta $07fd
 inx
 stx zrow
 cpx #5
 beq i2
 lda zlines,x        ; just below this row, before the next
 sec
 sbc #3
 jmp i3
i2: lda #250
i3: sta $d012
 jmp i4

bottom: lda #0         ; the places for the next picture
 sta zrow
 sta zt3
 ldx #5
i5: lda zx
 clc
 adc colx,x
 asl
 rol zt3
 ldy twice,x
 sta $d000,y
 dex
 bpl i5
 lda zship
 asl
 sta $d00c
 bcc i6
 lda zt3
 ora #$40
 sta zt3
i6: lda zdx
 asl
 sta $d00e
 bcc i7
 lda zt3
 ora #$80
 sta zt3
i7: lda zt3
 sta $d010
 lda #221
 sta $d00d
 lda zdy
 sta $d00f
 lda #$40
 ldx zmode
 cpx #2
 bne i8
 ldy ztimer          ; the ship bursts
 cpy #40
 ldy #$a7
 bcs i9
 lda #0
i8: ldy #$a6
i9: sty $07fe
 ldx zdive
 beq i10
 ora #$80
 ldy #$a8
 cpx #2
 bcc i11
 ldy #$a7
i11: sty $07ff
i10: sta $d015
 lda zlines
 sec
 sbc #3
 sta $d012
 inc zframe
 lda #$ff
 sta $d019
 jsr sound
i4: lda #$ff
 sta $d019
 pla
 tay
 pla
 tax
 pla
nmi: rti

zt3    = $3a
colx: .byte 0,17,34,51,68,85
rowy: .byte 0,23,46,69,92
bits: .byte 1,2,4,8,16,32
twice: .byte 0,2,4,6,8,10
six: .byte 0,6,12,18,24
rowco: .byte 10,7,13,3,14
starco: .byte 7,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,7,7,7,7,7,7,7,7,7,7,0,0,0,0,0,0,1,14,15,12
haste: .byte 9,7,6,5,4,3,2,1,1,0
dots: .byte $c0,$30,$0c,$03
shapes: .byte $80,$90,$a0,$b0,$c0
kinds: .byte 3,3,3,3,3,3,2,2,2,2,2,2,2,2,2,2,2,2,1,1,1,1,1,1,1,1,1,1,1,1
col: .byte 0,1,2,3,4,5,0,1,2,3,4,5,0,1,2,3,4,5,0,1,2,3,4,5,0,1,2,3,4,5
row: .byte 0,0,0,0,0,0,1,1,1,1,1,1,2,2,2,2,2,2,3,3,3,3,3,3,4,4,4,4,4,4
rowl: {rowl}
rowh: {rowh}
tscore: {tscore}
tbst: {tbst}
tname: {tname}
tkey: {tkey}
tover: {tover}
tbest: {tbest}
tnext: {tnext}
stars: {stars}
tiles: {tiles}
 .org $2800
{sprites}
{player}
