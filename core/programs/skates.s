; SKATES: every star on the ice, and no way to stop but against something.
;
; A place is one byte: 18 across, 11 down. The levels are found and solved by
; skates.py, so each can be done, in as few moves as it says.

zframe = $10
zseen  = $11
zmode  = $12        ; 0 title, 1 standing, 2 sliding, 3 done, 4 all done
zlevel = $13
zpos   = $14        ; the place, and the sprite: half X, and line
zsx    = $15
zsy    = $16
zdir   = $17        ; 0 up, 1 down, 2 left, 3 right
zleft  = $18        ; pixels to the next place
zfast  = $19        ; pixels a frame
zwant  = $1a        ; the direction asked for, 255 none
zold   = $1b
zstars = $1c        ; how many there are, and which are taken
zmask  = $1d
zmoves = $1e
zdeep  = $1f        ; moves that can be taken back
zptr   = $20
zdat   = $22
zi     = $24
zt     = $25
zc     = $26
zcol   = $27        ; color and first letter of what is put down
znew   = $29
zfire  = $2a
zfew   = $2b
best   = $02a8      ; levels done, two digits, kept by the app
map    = $c000
backp  = $c100      ; where it was before each move, and the stars it had
backm  = $c200
starat = $c300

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
 lda #255
 sta zwant
 lda #tnglass
 jsr song
 lda best            ; begin where one left off
 asl
 sta zt
 asl
 asl
 clc
 adc zt
 adc best+1
 cmp #30
 bcc c2
 lda #0
c2: sta zlevel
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
 and #31             ; the stars twinkle, all 32 frames
 bne f1
 jsr twinkle
f1: jsr stick
 ldx zmode
 bne f2
 jsr attitle
 jmp frame
f2: dex
 bne f3
 jsr standing
 jmp frame
f3: dex
 bne f4
 jsr sliding
 jmp frame
f4: lda znew
 beq frame
 lda zmode
 cmp #4
 beq f5
 inc zlevel
 lda zlevel
 cmp #30
 beq f6
 jsr begin
 jmp frame
f6: lda #4
 sta zmode
 lda #<tall
 ldy #>tall
 jsr foot
 jmp frame
f5: lda #0
 sta zlevel
 jsr title
 jmp frame

; ---- the title: the skater goes to and fro under the name ----

title: ldx #30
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
 jsr number
 lda #<tkey
 ldy #>tkey
 jsr foot
 lda #0
 sta zmode
 lda #3
 sta zdir
 lda #16
 sta zleft
 lda #2
 sta zfast
 rts
number: ldx zlevel
 inx
 txa
 jsr digits
 stx $061c
 sta $061d
 rts

attitle: ldx zwant
 cpx #2
 bcc g3
 cpx #255
 beq g2
 lda best            ; as far as the next one that isn't done
 asl
 sta zt
 asl
 asl
 clc
 adc zt
 adc best+1
 cmp #30
 bcc g0
 lda #29
g0: sta zt
 cpx #2
 beq g1
 lda zlevel
 cmp zt
 bcs g2
 inc zlevel
 bcc g4
g1: lda zlevel
 beq g2
 dec zlevel
g4: lda #fxtick
 jsr effect
 jsr number
g2: lda #255
 sta zwant
 lda zfire
 beq g5
g3: jmp begin
g5: jsr glide
 bne g6
 ldx zdir            ; at a wall: turn round
 jsr ahead
 cmp #4
 bcc g6
 lda zdir
 eor #1
 sta zdir
 jsr face
g6: rts

; ---- a level ----

begin: ldx zlevel
 jsr load
 lda #1
 sta zmode
 lda #0
 sta zmoves
 sta zdeep
 sta zmask
 lda #255
 sta zwant
 ldx #39
b1: lda thead,x
 sta $0400,x
 lda #1
 sta $d800,x
 dex
 bpl b1
 ldx zlevel
 inx
 txa
 jsr digits
 stx $0406
 sta $0407
 lda zfew
 jsr digits
 stx $0424
 sta $0425
 lda #<tplay
 ldy #>tplay
 jsr foot
panel: lda zmoves
 jsr digits
 stx $0419
 sta $041a
 ldx zstars          ; how many are left
 lda zmask
p1: lsr
 bcc p2
 dex
p2: cmp #0
 bne p1
 txa
 ora #$30
 sta $0410
 rts

standing: lda zfire
 beq s1
 jmp undo
s1: ldx zwant
 cpx #255
 beq s3
 stx zdir
 jsr face
 lda #255
 sta zwant
 ldx zdir
 jsr ahead
 cmp #4
 bcs s4
 ldx zdeep           ; to go back to
 cpx #255
 bne s2
 ldx #0              ; the first one is forgotten
s5: lda backp+1,x
 sta backp,x
 lda backm+1,x
 sta backm,x
 inx
 cpx #254
 bne s5
 dec zdeep
 ldx zdeep
s2: lda zpos
 sta backp,x
 lda zmask
 sta backm,x
 inc zdeep
 lda zmoves
 cmp #99
 bcs s6
 inc zmoves
s6: jsr panel
 lda #fxslide
 jsr effect
 lda #16
 sta zleft
 lda #4
 sta zfast
 lda #2
 sta zmode
s3: rts
s4: lda #fxtick
 jmp effect

undo: ldx zdeep
 beq s3
 dex
 stx zdeep
 lda backp,x
 sta zpos
 lda backm,x
 sta zmask
 sta zc
 lda zmoves
 beq u0
 dec zmoves
u0: lda #0
 sta zi
u1: ldx zi             ; the stars as they were
 cpx zstars
 beq u3
 ldy starat,x
 lsr zc
 lda #3
 bcc u2
 lda #0
u2: jsr put
 inc zi
 bne u1
u3: jsr stand
 lda #fxtick
 jsr effect
 jmp panel

sliding: jsr glide
 bne s3
 lda #8              ; after the first place it is twice as fast
 sta zfast
 ldy zpos
 lda map,y
 cmp #3
 bne v2
 ldx #0              ; a star: which one?
 lda #1
v1: pha
 tya
 cmp starat,x
 beq v3
 pla
 asl
 inx
 bne v1
v3: pla
 ora zmask
 sta zmask
 lda #0
 jsr put
 lda #fxcatch
 jsr effect
 jsr panel
 lda #0
v2: cmp #2             ; snow stops it, and so does what is in the way
 beq v4
 ldx zdir
 jsr ahead
 cmp #4
 bcs v4
 rts
v4: lda #1
 sta zmode
 ldx zstars
 lda zmask
v5: lsr
 bcc v6
 dex
v6: cmp #0
 bne v5
 cpx #0
 bne v7
 jmp done
v7: lda #fxland
 jmp effect

done: lda #3
 sta zmode
 lda #fxbest
 jsr effect
 ldx zlevel          ; the furthest so far?
 inx
 txa
 jsr digits
 and #15
 tay
 txa
 and #15
 cmp best
 bcc d2
 bne d1
 cpy best+1
 bcc d2
d1: sta best
 sty best+1
d2: lda #<tdone
 ldy #>tdone
 ldx zmoves
 cpx zfew
 bne d3
 lda #<tfew
 ldy #>tfew
d3: jmp foot

; One frame of the way to the next place. Z set: it is there.
glide: ldx zdir
 lda zfast
 lsr
 cpx #2
 bcc m1
 bne m0
 eor #$ff            ; left, half pixels
 clc
 adc #1
m0: clc
 adc zsx
 sta zsx
 jmp m3
m1: lda zfast
 cpx #0
 bne m2
 eor #$ff
 clc
 adc #1
m2: clc
 adc zsy
 sta zsy
m3: lda zleft
 sec
 sbc zfast
 sta zleft
 bne m4
 lda #16
 sta zleft
 lda zpos
 clc
 adc delta,x
 sta zpos
 lda #0
m4: rts

ahead: lda zpos        ; what is there, in direction X
 clc
 adc delta,x
 tay
 lda map,y
 rts

; ---- pictures ----

load: lda levl,x       ; level X: two kinds in a byte, then the start, the
 sta zdat            ; fewest moves
 lda levh,x
 sta zdat+1
 lda #0
 sta $d015
 sta zstars
 sta zmask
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
 iny
 lda (zdat),y
 sta zfew
 ldy #0              ; row by row
l2: lda map,y
 cmp #3
 bne l3
 ldx zstars
 pha
 tya
 sta starat,x
 pla
 inc zstars
l3: jsr put
 iny
 cpy #198
 bne l2
 lda #3
 sta zdir
 jsr stand
 jsr face
 lda #1
 sta $d015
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
 lda zcol
 pha
q5: ldx spot,y
 pla
 pha
q3: sta $d800,x
 dey
 bpl q5
 pla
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

stand: lda zpos        ; the sprite where the place is
 ldx #0
r1: cmp #18
 bcc r2
 sbc #18
 inx
 bne r1
r2: asl
 asl
 asl
 clc
 adc #18
 sta zsx
 txa
 asl
 asl
 asl
 asl
 clc
 adc #63
 sta zsy
 lda #16
 sta zleft
 rts

face: lda zdir
 clc
 adc #$a0
 sta $07f8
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

twinkle: ldx #31       ; the other star
w2: lda $2260,x
 eor other,x
 sta $2260,x
 dex
 bpl w2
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
 lda zsx
 asl
 sta $d000
 lda #0
 rol
 sta $d010
 lda zsy
 sta $d001
 jsr sound
 inc zframe
 pla
 tay
 pla
 tax
 pla
nmi: rti

bits: .byte 1,2,4,8
delta: .byte 238,18,255,1
spot: .byte 0,1,40,41
tint: .byte 6,6,14,7,15,15,0,5
{texts}
rowl: {rowl}
rowh: {rowh}
levl: {levl}
levh: {levh}
{player}
other: {other}
tiles: {tiles}
 .org $2800
{sprites}
{levels}
