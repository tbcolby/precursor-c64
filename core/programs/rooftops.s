; ROOFTOPS: run over the roofs, jump the gaps, catch the parcels.
;
; The town scrolls smoothly: $D016 moves it by up to 7 pixels, then the screen
; is moved by a letter and a new column is drawn at the right. A raster
; interrupt keeps the score and the sky still.
;
; Screen rows 0 to 9 stand still, 10 to 24 scroll.

zrow   = $10        ; pointer
zf     = $12        ; pixels scrolled since the last whole letter
zfr    = $13        ; and 256ths of a pixel
zsl    = $14        ; speed
zsh    = $15
zy     = $16        ; feet: 64 is the top of the scrolling part
zyf    = $17
zvl    = $18        ; speed downwards
zvh    = $19
zair   = $1a        ; 0 on a roof, else frames in the air
zjmp   = $1b        ; jumps since the last roof
zwant  = $1c        ; frames for which a press on fire still counts
zfire  = $1d
zbase  = $1e        ; first column in the ring of heights
zframe = $1f        ; counted by the interrupt
zseen  = $20
zlev   = $21
zlives = $22
zdist  = $23        ; columns still to go in this night
zdisth = $24
zanim  = $25
zsd    = $26
zse    = $27
zrx    = $28
; the town that comes next
zgleft  = $29        ; columns left of this building or gap
zgkind  = $2a        ; 0 gap, 1 building
zgroof  = $2b        ; its roof, 0 to 14
zgcol   = $2c        ; column within it
zgthing = $2d        ; column with something on it, or 255
zgwhat  = $2e        ; 1 chimney, 2 parcel
zgwide  = $2f
zt     = $30
zt2    = $31
zscr   = $32        ; pointer
zst    = $34        ; 0 title, 1 playing, 2 falling
zmsg   = $35        ; frames that a message stays
zbirdx = $36        ; 0: none
zbirdy = $37
zstep  = $38
zcol   = $39
zcp    = $3a        ; pointer
zhouse = $3d
zgtint = $3c        ; the colour of this house
best   = $02a8      ; five digits, kept by the app
score  = $02b0
heights = $c000     ; ring of 64: roof of each column, 255 for a gap
things = $c040      ; 0, 1 chimney, 2 parcel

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
 sta $d015
 sta $d020
 sta $d021
 sta $d011
 lda $d012
 ora #1
 sta zsd
 lda #$c5
 sta zse
 lda #$33            ; letters and digits from the machine's own font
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
 lda #$35            ; no KERNAL: the interrupt vector is ours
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
 ldx #0
c2: lda skyco,x
 sta $d800,x
 lda skyco+144,x
 sta $d890,x
 lda #1
 sta $d990,x
 sta $da90,x
 sta $dae8,x
 cpx #120            ; parcels hang in the first three rows of the town
 bcs c2b
 lda #13
 sta $d990,x
c2b:
 inx
 bne c2
 ldx #46             ; sprites: runner, his outline, moon, bird
c3: lda regs,x
 sta $d000,x
 dex
 bpl c3
 lda #$ff
 sta $dc02
 sta $dc00
 lda #0
 sta $dc03
 sta zst
 sta zframe
 sta zseen
 lda #$ac
 sta $07fa
 jsr sky
 jsr newgame
 jsr title
 lda #tnroofs
 jsr song
 lda #1
 sta $d01a
 lda #$ff
 sta $d019
 cli

; ---- once a frame, from the bottom of the picture on ----

frame: lda zframe
 cmp zseen
 beq frame
 sta zseen
 jsr stick
 lda zst
 beq waiting
 cmp #2
 beq falling
 jsr scroll
 jsr run
 jsr bird
 jsr show
 jsr message
 jmp frame

waiting: jsr rnd
 jsr anykey
 bne frame
 jsr newgame
 lda #1
 sta zst
 lda #0
 sta zwant
 jsr sky
 jsr panel
 jsr night
 jmp frame

falling: lda zvl
 clc
 adc #$60
 sta zvl
 lda zvh
 adc #0
 sta zvh
 clc
 adc zy
 sta zy
 inc zanim
 jsr show
 lda zy
 cmp #215
 bcc frame
 lda #4
 sta $d015
 ldx #30
f1: jsr vsync
 dex
 bne f1
 dec zlives
 jsr panel
 lda zlives
 beq over
 jsr town
 lda #1
 sta zst
 jmp frame

over: jsr better
 jsr panel
 lda #<tover
 ldy #>tover
 ldx zt
 beq o1
 lda #fxbest
 jsr effect
 lda #<tbest
 ldy #>tbest
o1: jsr say
 lda #<tkey
 ldy #>tkey
 jsr say2
 ldx #40
o2: jsr vsync
 dex
 bne o2
o3: jsr rnd
 jsr anykey
 bne o3
 jsr newgame
 lda #1
 sta zst
 jsr sky
 jsr panel
 jsr night
 jmp frame

vsync: lda zframe
v1: cmp zframe
 beq v1
 lda zframe
 sta zseen
 rts

; ---- playing ----

newgame: ldx #4
 lda #0
n1: sta score,x
 dex
 bpl n1
 sta zlev
 sta zbirdx
 sta zmsg
 lda #3
 sta zlives
 jsr level
town: lda #0            ; an easy start: one wide roof
 sta zbase
 sta zf
 sta zfr
 sta zair
 sta zjmp
 sta zvl
 sta zvh
 sta zyf
 sta zwant
 sta zbirdx
 lda #1
 sta zgkind
 lda #6
 sta zgroof
 lda #14
 sta zgtint
 lda #46
 sta zgleft
 sta zgwide
 lda #0
 sta zgcol
 lda #255
 sta zgthing
 lda #112
 sta zy
 lda #0
 sta zcol
t1: jsr column
 inc zcol
 lda zcol
 cmp #40
 bne t1
 dec zcol
 rts

level: ldx zlev          ; speed and length of a night
 cpx #7
 bcc l1
 ldx #7
l1: lda speedl,x
 sta zsl
 lda speedh,x
 sta zsh
 lda #<260
 sta zdist
 lda #>260
 sta zdisth
 rts

scroll: lda zfr
 clc
 adc zsl
 sta zfr
 lda zf
 adc zsh
 cmp #8
 bcs s1
 sta zf
 rts
s1: sbc #8
 pha
 ldx #0
s2:
{shift}
 inx
 cpx #39
 jne s2
 inc zbase
 lda #39
 sta zcol
 jsr column
 pla
 sta zf
 inc zstep           ; a point every eight columns
 lda zstep
 and #7
 bne s3
 ldx #4
 lda #1
 jsr add
s3: lda zdist
 bne s4
 dec zdisth
s4: dec zdist
 lda zdist
 ora zdisth
 bne s5
 inc zlev            ; the next night: faster, and fifty points
 jsr level
 jsr night
 ldx #3
 lda #5
 jsr add
s5: rts

night: lda #fxnight
 jsr effect
 ldx #17
 lda zlev
 clc
 adc #$31
 cmp #$3a
 bcc g1
 lda #$39
g1: sta tnight+{digit}
 lda #<tnight
 ldy #>tnight
 jsr say
 lda #110
 sta zmsg
 rts

message: lda zmsg
 beq m1
 dec zmsg
 bne m1
 jmp stars
m1: rts

; The runner. Heights count downwards.
run: lda zair
 beq r1
 lda zvl             ; falling faster and faster
 clc
 adc #$3a
 sta zvl
 lda zvh
 adc #0
 sta zvh
r1: lda zy
 sta zt
 lda zyf
 clc
 adc zvl
 sta zyf
 lda zy
 adc zvh
 sta zy
 cmp #30
 bcs r2
 lda #30
 sta zy
r2: lda zf            ; the roof under the heel, then under the toe
 clc
 adc #76
 jsr under
 sta zt2
 lda zf
 clc
 adc #86
 jsr under
 cmp zt2
 bcs r3
 sta zt2             ; the higher of the two
r3: lda zt2
 cmp #255
 beq gap
 cmp zy
 beq land
 bcs gap             ; still above it
 lda zvh             ; feet below the roof: were they above just now?
 bmi gap
 lda zt
 sec
 sbc zt2
 bcc land
 cmp #7
 bcc land
 jmp crash
land: lda zt2
 sta zy
 lda zair
 cmp #4
 bcc land2
 lda #fxland
 jsr effect
land2:
 lda #0
 sta zyf
 sta zvl
 sta zvh
 sta zair
 sta zjmp
 beq r4
gap: inc zair
 bne r4
 dec zair
r4: lda zwant         ; jump: from a roof, just after it, or once more in the air
 beq r7
 dec zwant
 lda zair
 cmp #7
 bcc r5
 lda zjmp
 cmp #2
 bcs r7
 lda #2
 sta zjmp
 lda #fxjump2
 jsr effect
 lda #$3c            ; the second jump is smaller
 sta zvl
 lda #$fc
 sta zvh
 bne r6
r5: lda #fxjump
 jsr effect
 lda #1
 sta zjmp
 lda #$70
 sta zvl
 lda #$fb
 sta zvh
 lda #7
 sta zair
r6: lda #0
 sta zwant
r7: lda zy
 cmp #200
 bcc r8
 jmp crash
r8: lda zf            ; something in the way or to take?
 clc
 adc #84
 jsr place
 lda things,x
 beq r9
 cmp #1
 beq chimney
 lda heights,x       ; a parcel hangs four letters above the roof
 sec
 sbc #34
 sec
 sbc zy
 bpl r10
 eor #255
r10: cmp #17
 bcs r9
 lda #0
 sta things,x
 lda heights,x
 jsr rowof
 sec
 sbc #5
 tax
 lda rowl,x
 sta zscr
 lda rowh,x
 sta zscr+1
 ldy zcol
 lda #32
 sta (zscr),y
 lda #fxcoin
 jsr effect
 ldx #3              ; ten points
 lda #1
 jsr add
r9: rts
chimney: lda heights,x
 sec
 sbc #13
 cmp zy
 bcs r9
crash: lda #fxcrash
 jsr effect
 lda #2
 sta zst
 lda #0
 sta zvl
 lda #$fd
 sta zvh
 rts

; A: pixel from the left, before scrolling. Gives the roof there as a height, or 255.
under: jsr place
 lda heights,x
 rts
place: lsr            ; X: its place in the ring, zcol: its column
 lsr
 lsr
 sta zcol
 clc
 adc zbase
 and #63
 tax
 rts
rowof: sec            ; height to row
 sbc #64
 lsr
 lsr
 lsr
 rts

; Birds come from the third night on.
bird: lda zbirdx
 bne b1
 lda zlev
 cmp #2
 bcc b3
 jsr rnd
 cmp #3
 bcs b3
 lda #174            ; half the place, so it fits a byte
 sta zbirdx
 lda zy
 sec
 sbc #26
 sta zbirdy
b3: rts
b1: sec
 sbc zsh
 bcc b2
 sta zbirdx
 sec                 ; does it hit?
 sbc #50
 bcc b4
 cmp #11
 bcs b4
 lda zbirdy
 sec
 sbc zy
 clc
 adc #14
 cmp #22
 bcs b4
 jmp crash
b4: rts
b2: lda #0
 sta zbirdx
 rts

show: lda #100
 sta $d000
 sta $d002
 lda zy
 clc
 adc #45
 sta $d001
 sta $d003
 lda zst
 cmp #2
 beq w1
 lda zair
 beq w2
 lda #4              ; in the air
 bne w3
w1: lda zanim
 lsr
 lsr
 and #1
 clc
 adc #4
 bne w3
w2: lda zanim
 clc
 adc zsh
 sta zanim
 lsr
 lsr
 lsr
 and #3
w3: clc
 adc #$a0
 sta $07f8
 clc
 adc #6
 sta $07f9
 lda #7
 sta zt
 lda zbirdx
 beq w4
 asl
 sta $d006
 lda #0
 rol
 asl
 asl
 asl
 sta zt2
 lda zbirdy
 clc
 adc #45
 sta $d007
 lda zframe
 lsr
 lsr
 lsr
 and #1
 clc
 adc #$ad
 sta $07fb
 lda #15
 sta zt
 lda $d010
 and #$f7
 ora zt2
 sta $d010
w4: lda zt
 sta $d015
 rts

; ---- the town ----

; Draw column zcol from the generator, and remember its height.
column: lda zgleft
 bne k1
 jsr plan
k1: dec zgleft
 lda zcol
 clc
 adc zbase
 and #63
 tax
 lda #0
 sta things,x
 lda #255
 ldy zgkind
 beq k2
 lda zgroof
 asl
 asl
 asl
 clc
 adc #64
k2: sta heights,x
 lda zgkind
 beq k3
 lda zgcol
 cmp zgthing
 bne k3
 lda zgwhat
 sta things,x
k3: stx zt2
 ldx #0
k4: lda rowl,x
 sta zscr
 lda rowh,x
 sta zscr+1
 lda #32
 ldy zgkind
 beq k9
 cpx zgroof
 bcc k9
 bne k5
 lda #64             ; the roof
 bne k9
k5: lda #65             ; walls at both ends, windows between
 ldy zgcol
 beq k9
 lda #66
 ldy zgleft
 beq k9
 txa
 eor zgroof
 and #1
 beq k6
 tya
 and #1
 beq k6
 stx zt
 jsr rnd
 ldx zt
 cmp #90
 lda #67
 bcs k9
k6: lda #32
k9: ldy zcol
 sta (zscr),y
 jsr dye
 inx
 cpx #15
 bne k4
 inc zgcol
 ldx zt2             ; and what stands or hangs there
 lda things,x
 beq k12
 cmp #1
 beq k11
 lda zgroof
 sec
 sbc #5
 tax
 lda #70
 bne k10
k11: ldx zgroof
 dex
 lda #69
 jsr k10
 dex
 lda #68
k10: pha
 lda rowl,x
 sta zscr
 lda rowh,x
 sta zscr+1
 ldy zcol
 pla
 sta (zscr),y
 jsr dye
k12: rts

; The colour for letter A at zscr, Y.
dye: pha
 lda zscr
 sta zcp
 lda zscr+1
 clc
 adc #$d4
 sta zcp+1
 pla
 sec
 sbc #64
 bcc d2              ; nothing there
 cmp #3              ; roof and walls: this house's own
 bcc d1
 tay
 lda tints,y
 bne d3
d1: lda zgtint
d3: ldy zcol
 sta (zcp),y
d2: rts
tints: .byte 0,0,0,7,10,10,13
houses: .byte 14,3,15,4,13,14,10,12

; What comes next: a gap after a building, a building after a gap.
plan: lda #0
 sta zgcol
 lda #255
 sta zgthing
 lda zgkind
 beq p1
 lda #0
 sta zgkind
 jsr rnd
 and #1
 clc
 adc #3
 adc zsh             ; wider when it goes faster
 sta zgleft
 rts
p1: lda #1
 sta zgkind
 inc zhouse
 lda zhouse
 and #7
 tay
 lda houses,y
 sta zgtint
 jsr rnd
 and #7
 clc
 adc #11
 adc zsh
 adc zsh
 sta zgleft
 sta zgwide
 jsr rnd             ; a roof up to two higher or three lower
 and #7
 cmp #6
 bcc p2
 lda #2
p2: clc
 adc zgroof
 sec
 sbc #2
 cmp #5
 bcs p3
 lda #5
p3: cmp #11
 bcc p4
 lda #10
p4: sta zgroof
 jsr rnd
 cmp #60
 bcc p6              ; nothing on it
 ldy #2
 cmp #150
 bcs p5
 lda zlev            ; no chimneys in the first night
 beq p5
 ldy #1
p5: sty zgwhat
 lda zgwide
 lsr
 clc
 adc #1
 sta zgthing
p6: rts

; ---- sky, panel and words ----

sky: ldx #0
y1: lda skyline,x
 sta $0400,x
 lda skyline+144,x
 sta $0490,x
 inx
 bne y1
 rts
stars: ldx #79           ; put the sky behind the message back
y2: lda skyline+80,x
 sta $0450,x
 dex
 bpl y2
 rts

panel: ldx #4
q1: lda score,x
 clc
 adc #$30
 sta $0406,x
 lda best,x
 clc
 adc #$30
 sta $0422,x
 dex
 bpl q1
 ldx #3
q2: lda #32
 cpx zlives
 bcs q3
 lda #71
q3: sta $0412,x
 dex
 bpl q2
 rts

add: clc              ; A at digit X of the score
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

better: ldx #0          ; a new best? zt says so
 stx zt
h1: lda score,x
 cmp best,x
 bcc h3
 bne h2
 inx
 cpx #5
 bne h1
 rts
h2: inc zt
 ldx #4
h4: lda score,x
 sta best,x
 dex
 bpl h4
h3: rts

title: jsr panel
 lda #<tname
 ldy #>tname
 jsr say
 lda #<tkey
 ldy #>tkey
 jsr say2
 lda #$a0             ; he is there already, standing on the roof
 sta $07f8
 lda #$a6
 sta $07f9
 lda #7
 sta $d015
 rts
say: sta zrow         ; 24 letters at row 2
 sty zrow+1
 ldy #23
e1: lda (zrow),y
 sta $0458,y
 dey
 bpl e1
 rts
say2: sta zrow
 sty zrow+1
 ldy #23
e2: lda (zrow),y
 sta $04a8,y
 dey
 bpl e2
 rts

; ---- joystick 2, and any key to start ----

stick: lda $dc00
 eor #$ff
 and #$11            ; fire or up
 beq i1
 ldx zfire
 bne i2
 ldx #9
 stx zwant
i1: sta zfire
i2: rts

anykey: lda $dc00      ; Z clear while nothing is pressed
 and #$1f
 cmp #$1f
 bne j1
 lda #0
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

; ---- interrupts: line 129 lets the town scroll, line 250 stops it ----

irq: pha
 txa
 pha
 tya
 pha
 ldx #3              ; which part this is, by its line
 lda $d012
cmp #240
 bcc u1
 ldx #0
 beq u1b
u1: cmp lines-1,x
 bcs u1b
 dex
 bne u1
u1b:
 lda $d012
u2: cmp $d012          ; a new sky on a new line
 beq u2
 lda skies,x
 sta $d021
 lda lines,x
 sta $d012
 cpx #3
 bcc u3
 lda #7              ; the town moves
 sec
 sbc zf
 sta $d016
 lda #$ff
 sta $d019
 jsr sound
 jmp u4
u3: cpx #0
 bne u4
 lda #8              ; under the picture
 sta $d016
 lda #$1b
 sta $d011
 inc zframe
u4: lda #$ff
 sta $d019
 pla
 tay
 pla
 tax
 pla
nmi: rti
; what is there from this line on, and the line where the next one starts
skies: .byte 0,6,4,0
lines: .byte 66,98,129,250

rowl: {rowl}
rowh: {rowh}
speedl: .byte 0,64,128,192,0,64,128,192
speedh: .byte 2,2,2,2,3,3,3,3
; sprite places, X high bits, control, border and colours
regs: .byte 100,157,100,157,24,62,0,0,0,0,0,0,0,0,0,0
 .byte 4,$0b,250,0,0,4,8,4,$18,0,0,0,0,4,0,0
 .byte 0,0,0,0,0,0,0,1,0,7,3,0,0,0,0
tname: {tname}
tkey: {tkey}
tover: {tover}
tbest: {tbest}
tnight: {tnight}
skyline: {skyline}
skyco: {skyco}
tiles: {tiles}
 .org $2800
{sprites}
{player}
