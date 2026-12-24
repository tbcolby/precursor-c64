; LAMPLIGHTER: light every lamp in town, while the wind blows them out.
;
; A place is one byte: 18 across, 11 down. Sprite 0 is the lamplighter, 1 to 5
; are gusts. Each is on its way from one place to the next, zleft pixels off.

zframe = $10
zseen  = $11
zmode  = $12        ; 0 title, 1 playing, 2 blown out, 3 all lit, 4 over
znight = $13
zlamps = $14        ; how many lamps, and how many are lit
zlit   = $15
zlives = $16
zgusts = $17        ; the last gust
zspeed = $18        ; of the gusts: 256 is a step in every frame
zacc   = $19
zwant  = $1a
zold   = $1b
zfire  = $1c
ztimer = $1d
zsafe  = $1e        ; frames in which no gust can touch
zrnd   = $1f
zptr   = $20
zdat   = $22
zi     = $24
zt     = $25
zc     = $26
zcol   = $27        ; color and first letter of what is put down
znew   = $29
zhunt  = $2a        ; how often of 256 a gust comes for you
zblow  = $2b        ; how many of 256 lamps a gust puts out
zpos   = $30        ; six of each: the place, half X, line,
zsx    = $36
zsy    = $3c
zdir   = $42        ; 0 up, 1 down, 2 left, 3 right
zleft  = $48        ; pixels to the next place, 0: it is there
best   = $02a8
score  = $02b0
map    = $c000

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
 sta $d010
 sta $d017
 sta $d01b
 sta $d01c
 sta $d01d
 lda $d012
 ora #1
 sta zrnd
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
 ldx #5
c3: lda #3
 sta $d027,x
 dex
 bpl c3
 lda #1
 sta $d027
 lda #$ff
 sta $dc02
 sta $dc00
 lda #0
 sta $dc03
 sta zframe
 sta zseen
 sta zold
 ldx #4
c4: sta score,x
 dex
 bpl c4
 jsr title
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
 jsr stick
 ldx zmode
 bne f1
 jsr gusts            ; the title
 lda znew
 beq frame
 jsr newgame
 jmp frame
f1: dex
 bne f2
 jsr playing
 jmp frame
f2: dec ztimer
 bne frame
 dex
 bne f3
 jsr again            ; blown out: the same night goes on
 jmp frame
f3: dex
 bne f4
 inc znight
 jsr night
 jmp frame
f4: jsr title
 jmp frame

title: lda #0
 sta zmode
 lda #tnsun
 jsr song
 ldx #5
 jsr load
 ldx #23
t1: lda tname,x
 sta $04f8,x
 lda tsay1,x
 sta $0570,x
 lda tsay2,x
 sta $05c0,x
 lda tsay3,x
 sta $0610,x
 lda #1
 sta $d8f8,x
 sta $d970,x
 sta $d9c0,x
 sta $da10,x
 dex
 bpl t1
 lda #3
 sta zgusts
 lda #160
 sta zspeed
 lda #0
 sta zhunt
 jsr scatter
 jsr panel
 lda #<tkey
 ldy #>tkey
 jsr foot
 lda #$0f
 sta $d015
 rts

newgame: lda #0
 sta znight
 ldx #4
n1: sta score,x
 dex
 bpl n1
 lda #4
 sta zlives
 lda #tnboats
 jsr song
night: lda znight      ; five towns, one after the other
n2: cmp #5
 bcc n3
 sbc #5
 bcs n2
n3: tax
 jsr load
 lda znight
 lsr
 clc
 adc #2
 cmp #6
 bcc n4
 lda #5
n4: sta zgusts
 ldx znight
 cpx #11
 bcc n5
 ldx #11
n5: lda speeds,x
 sta zspeed
 lda hunts,x
 sta zhunt
 lda blows,x
 sta zblow
again: lda #169          ; from the door in the south, as at first
 sta zpos
 jsr scatter
 lda #1
 sta zmode
 lda #100
 sta zsafe
 lda #255
 sta zwant
 jsr panel
 lda #<tplay
 ldy #>tplay
 jsr foot
show: ldx zgusts       ; the sprites that are in the game
 lda masks,x
 sta $d015
 rts

; ---- playing ----

playing: jsr walk
 jsr gusts
 lda zsafe
 beq p1
 dec zsafe
 jmp p5
p1: ldx zgusts          ; who is caught?
p2: lda zsx,x
 sec
 sbc zsx
 clc
 adc #4
 cmp #9
 bcs p3
 lda zsy,x
 sec
 sbc zsy
 clc
 adc #8
 cmp #17
 bcs p3
 lda #fxlost
 jsr effect
 dec zlives
 jsr panel
 lda #2
 sta zmode
 lda #70
 sta ztimer
 lda #<tout
 ldy #>tout
 ldx zlives
 bne p4
 lda #4
 sta zmode
 lda #200
 sta ztimer
 jsr better
 lda #<tover
 ldy #>tover
 ldx zt
 beq p4
 lda #<tbest
 ldy #>tbest
p4: jmp foot
p3: dex
 bne p2
p5: lda zlit
 cmp zlamps
 bne p6
 lda #3
 sta zmode
 lda #110
 sta ztimer
 lda #fxwave
 jsr effect
 lda zlives           ; a new flame, and a hundred points
 cmp #4
 bcs p7
 inc zlives
p7: lda #1
 ldx #2
 jsr add
 lda #<tdone
 ldy #>tdone
 jmp foot
p6: rts

walk: ldx #0
 ldy zwant
 cpy #255
 beq k3
 lda zleft
 beq k2
 tya                  ; turning round goes at once
 eor #1
 cmp zdir
 bne k3
k1: ldy zdir
 lda zpos
 clc
 adc delta,y
 sta zpos
 lda #16
 sec
 sbc zleft
 sta zleft
 tya
 eor #1
 sta zdir
 lda #255
 sta zwant
 bne k3
k2: lda zpos
 clc
 adc delta,y
 tay
 lda map,y
 cmp #4
 bcs k3
 lda zwant
 sta zdir
 lda #255
 sta zwant
k3: lda zleft
 bne k4
 ldy zdir
 lda zpos
 clc
 adc delta,y
 tay
 lda map,y
 cmp #4
 bcs k6              ; a house: stand
 lda #16
 sta zleft
 lda zfire
 beq k4
k4: jsr move
 bne k6
 ldy zpos
 lda map,y
 cmp #1
 bne k6
 lda #2              ; a lamp
 jsr put
 inc zlit
 lda #fxcatch
 jsr effect
 lda #1
 ldx #3
 jsr add
k6: lda zfire          ; Space turns round
 beq k7
 lda zdir
 eor #1
 sta zwant
k7: lda zdir
 asl
 sta zt
 lda zleft
 lsr
 lsr
 lsr
 and #1
 ora zt
 clc
 adc #$a0
 sta $07f8
 rts

; Sprite X goes two pixels. Z set: it is at the next place.
move: ldy zdir,x
 lda zsx,x
 clc
 adc stepx,y
 sta zsx,x
 lda zsy,x
 clc
 adc stepy,y
 sta zsy,x
 dec zleft,x
 dec zleft,x
 bne m1
 lda zpos,x
 clc
 adc delta,y
 sta zpos,x
 lda #0
m1: rts

gusts: lda zframe      ; they turn as they go
 lsr
 lsr
 lsr
 and #1
 clc
 adc #$a8
 ldx zgusts
g1: sta $07f8,x
 eor #1
 dex
 bne g1
 lda zacc
 clc
 adc zspeed
 sta zacc
 bcc g6
 ldx zgusts
g2: lda zleft,x
 bne g3
 jsr choose
 lda #16
 sta zleft,x
g3: jsr move
 bne g5
 ldy zpos,x
 lda map,y
 cmp #2
 bne g5
 jsr rnd              ; does the lamp go out?
 cmp zblow
 bcs g5
 stx zi
 lda zmode
 beq g4
 lda #1
 jsr put
 dec zlit
 lda #fxtick
 jsr effect
g4: ldx zi
g5: dex
 bne g2
g6: rts

; Where gust X goes on: anywhere open but back, and at times nearer to you.
choose: jsr rnd
 cmp zhunt
 bcs h3
 lda zsy,x
 sec
 sbc zsy
 ldy #0
 bcs h1
 iny
 eor #$ff
h1: cmp #16
 bcs h2
 ldy #2
 lda zsx,x
 cmp zsx
 bcs h2
 iny
h2: tya
 jmp h4
h3: jsr rnd
 and #3
h4: sta zt
 lda #4
 sta zc
h5: ldy zt
 tya
 eor #1
 cmp zdir,x
 beq h6
 lda zpos,x
 clc
 adc delta,y
 tay
 lda map,y
 cmp #4
 bcs h6
 lda zt
 sta zdir,x
 rts
h6: inc zt
 lda zt
 and #3
 sta zt
 dec zc
 bne h5
 lda zdir,x           ; nowhere else
 eor #1
 sta zdir,x
 rts

scatter: ldx zgusts    ; the gusts begin far from the door
r3: lda homes,x
 sta zpos,x
 txa
 and #3
 sta zdir,x
 lda #0
 sta zleft,x
 jsr stand
 dex
 bne r3
 ldx #0
 stx zleft
 jsr stand
 lda #3
 sta zdir
 lda #$a6
 sta $07f8
 rts

; ---- score ----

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
panel: ldx #39
a2: lda thead,x
 sta $0400,x
 lda #1
 sta $d800,x
 dex
 bpl a2
 ldx #4
a3: lda score,x
 clc
 adc #$30
 sta $0406,x
 lda best,x
 clc
 adc #$30
 sta $0422,x
 dex
 bpl a3
 ldx #0
a4: cpx zlives
 bcs a5
 lda #$4c             ; a small flame
 sta $0419,x
 inx
 cpx #4
 bne a4
a5: ldx znight
 inx
 txa
 jsr digits
 stx $0412
 sta $0413
 rts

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
 lda #fxbest
 jsr effect
 jsr panel
y3: rts

; ---- pictures ----

load: lda levl,x       ; town X: two kinds in a byte, then the start
 sta zdat
 lda levh,x
 sta zdat+1
 lda #0
 sta $d015
 sta zlamps
 sta zlit
 ldy #0
l1: lda (zdat),y
 pha
 tya
 asl
 tax
 pla
 pha
 lsr
 lsr
 lsr
 lsr
 sta map,x
 pla
 and #15
 sta map+1,x
 iny
 cpy #99
 bne l1
 lda (zdat),y
 sta zpos
 ldy #0
l2: lda map,y
 cmp #1
 bne l3
 inc zlamps
l3: jsr put
 iny
 cpy #198
 bne l2
 rts

put: sty zt            ; kind A at place Y: four letters
 sta map,y
 tax
 lda tint,x
 sta zcol
 txa
 asl
 asl
 ora #64
 sta zcol+1
 tya
 ldx #0
q1: cmp #18
 bcc q2
 sbc #18
 inx
 bne q1
q2: asl
 clc
 adc rowl,x
 sta zdat
 sta q3+1
 lda rowh,x
 adc #0
 sta zdat+1
 clc
 adc #$d4
 sta q3+2
 ldy #3
q5: ldx spot,y
 lda zcol
q3: sta $d800,x
 dey
 bpl q5
 lda zcol+1
 ldy #0
 sta (zdat),y
 clc
 adc #1
 iny
 sta (zdat),y
 adc #1
 ldy #40
 sta (zdat),y
 adc #1
 iny
 sta (zdat),y
 ldy zt
 rts

stand: lda zpos,x      ; sprite X where its place is
 ldy #0
r1: cmp #18
 bcc r2
 sbc #18
 iny
 bne r1
r2: asl
 asl
 asl
 clc
 adc #18
 sta zsx,x
 tya
 asl
 asl
 asl
 asl
 clc
 adc #63
 sta zsy,x
 rts

digits: ldx #$30       ; A as two signs: X and A
e1: cmp #10
 bcc e2
 sbc #10
 inx
 bne e1
e2: ora #$30
 rts

foot: sta zptr
 sty zptr+1
 ldy #39
w1: lda (zptr),y
 sta $07c0,y
 lda #1
 sta $dbc0,y
 dey
 bpl w1
 rts

rnd: lda zrnd
 asl
 bcc x1
 eor #$1d
x1: eor zframe
 bne x2
 lda #$5b
x2: sta zrnd
 rts

stick: lda $dc00
 eor #$ff
 and #31
 tax
 eor zold
 stx zold
 and zold
 sta znew
 ldx #3
i1: lda znew
 and bits,x
 beq i2
 stx zwant
i2: dex
 bpl i1
 lda znew
 and #16
 sta zfire
 rts

irq: pha
 txa
 pha
 tya
 pha
 lda #$ff
 sta $d019
 ldx #5
 ldy #10
j1: lda zsx,x
 asl
 sta $d000,y
 rol zcarry
 lda zsy,x
 sta $d001,y
 dey
 dey
 dex
 bpl j1
 lda zcarry
 and #63
 sta $d010
 lda zsafe            ; the light flickers while no gust can touch it
 and #8
 beq j2
 lda #7
 bne j3
j2: lda #1
j3: sta $d027
 jsr sound
 inc zframe
 pla
 tay
 pla
 tax
 pla
nmi: rti
zcarry = $2c

bits: .byte 1,2,4,8
delta: .byte 238,18,255,1
stepx: .byte 0,0,255,1
stepy: .byte 254,2,0,0
spot: .byte 0,1,40,41
masks: .byte 1,3,7,15,31,63
homes: .byte 0,34,19,178,163,28
speeds: .byte 90,102,112,122,132,142,152,162,172,184,196,208
blows: .byte 20,26,32,38,44,50,56,62,70,80,90,100
hunts: .byte 20,30,40,50,60,70,80,90,100,110,120,130
tint: .byte 11,15,7,0,14,14,0,5
{texts}
rowl: {rowl}
rowh: {rowh}
levl: {levl}
levh: {levh}
{player}
tiles: {tiles}
 .org $2800
{sprites}
{levels}
