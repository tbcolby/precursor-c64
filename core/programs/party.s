; PARTY: eight balls, two dancers, and letters as high as a third of the
; screen that say what you type.

zframe = $10
zseen  = $11
zscene = $12
ztime  = $13        ; low and high: frames in this scene
zfine  = $15
zbits  = $16        ; columns of the letter that are still to come
zchr   = $17        ; pointer to its shape
zsay   = $19        ; where in the words, low and high
zown   = $1b        ; not 0: somebody typed
zlen   = $1c
zkey   = $1d
zold   = $1e
zt     = $1f
zi     = $20
zstep  = $21
zptr   = $22        ; the shape: X of the balls, then their lines
zpt2   = $24
zcol   = $26
zmask  = $27
zdance = $28
zbeat  = $29
zxt    = $30        ; where each sprite is to be
zyt    = $38
zx     = $40        ; and where it is: half X, line
zy     = $48
typed  = $c000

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
 sta $d01b
 sta $d01c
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
 ldx #0
c2: lda sky,x
 sta $0400,x
 lda sky+200,x
 sta $04c8,x
 lda #32
 sta $05c8,x
 sta $06c8,x
 sta $06e8,x
 lda #12
 sta $d800,x
 sta $d8c8,x
 lda #7
 sta $d9c8,x
 sta $dac8,x
 sta $dae8,x
 inx
 bne c2
 ldx #39
c3: lda thint,x
 sta $07c0,x
 lda #1
 sta $dbc0,x
 lda #64
 sta $0630,x
 sta $0798,x
 lda #14
 sta $da30,x
 sta $db98,x
 dex
 bpl c3
 ldx #7
c4: lda tint,x
 sta $d027,x
 lda #80
 sta zx,x
 lda #110
 sta zy,x
 dex
 bpl c4
 lda #0
 sta zframe
 sta zseen
 sta zscene
 sta ztime
 sta ztime+1
 sta zfine
 sta zown
 sta zlen
 sta zold
 sta zstep
 sta zdance
 sta zmask
 lda #<words
 sta zsay
 lda #>words
 sta zsay+1
 lda #tnparty
 jsr song
 jsr scene
 lda #1
 sta $d01a
 lda #250
 sta $d012
 lda #$1b
 sta $d011
 lda #$ff
 sta $d015
 sta $d019
 cli

frame: lda zframe
 cmp zseen
 beq frame
 sta zseen
 jsr scroll
 jsr keys
 jsr move
 inc ztime
 bne f1
 inc ztime+1
f1: lda ztime+1        ; a scene is 384 frames, four bars
 beq frame
 lda ztime
 cmp #128
 bne frame
 lda #0
 sta ztime
 sta ztime+1
 inc zscene
 lda zscene
 cmp #6
 bne f2
 lda #0
 sta zscene
f2: jsr scene
 jmp frame

scene: ldx zscene      ; the shape, or 255 for the dancers
 lda shapes,x
 sta zdance
 bmi d1
 sta zptr+1
 clc
 adc #2
 sta zpt2+1
 lda #0
 sta zptr
 sta zpt2
 sta $d017
 sta $d01d
 rts
d1: ldx #7
d2: lda dancex,x
 sta zx,x
 lda dancey,x
 sta zy,x
 dex
 bpl d2
 lda #255
 sta $d017
 sta $d01d
 rts

; ---- the sprites ----

move: bit zdance
 bpl v1
 lda zstp             ; the dancers: 16 pictures, one for each step of the tune
 cmp zbeat
 beq v3
 bcc v2
 inc zstep
v2: sta zbeat
v3: lda zstep
 and #15
 asl
 asl
 adc #{dance}
 ldx #0
v4: sta $07f8,x
 clc
 adc #1
 inx
 cpx #4
 bne v4
 lda zstep            ; the other one is half a dance behind
 eor #8
 and #15
 asl
 asl
 adc #{dance}
v5: sta $07f8,x
 clc
 adc #1
 inx
 cpx #8
 bne v5
 rts
v1: lda ztime          ; the balls: 64 places on their way
 lsr
 and #63
 sta zstep
 ldx #0
b1: ldy zstep
 lda (zptr),y
 cmp zx,x
 beq b4
 bcc b2
 sbc zx,x             ; a quarter nearer, and one at least
 lsr
 lsr
 adc zx,x
 cmp zx,x
 bne b3
 adc #0
 jmp b3
b2: sta zt
 lda zx,x
 sbc zt
 clc
 adc #4
 lsr
 lsr
 sta zt
 lda zx,x
 sec
 sbc zt
b3: sta zx,x
b4: lda (zpt2),y
 tay
 and #127
 clc
 adc #50
 sta zt
 lda #{ball}
 cpy #128
 bcc b5
 lda #{ball}+1
b5: sta $07f8,x
 lda zt
 cmp zy,x
 beq b8
 bcc b6
 sbc zy,x
 lsr
 lsr
 adc zy,x
 cmp zy,x
 bne b7
 adc #0
 jmp b7
b6: lda zy,x
 sec
 sbc zt
 clc
 adc #4
 lsr
 lsr
 sta zt
 lda zy,x
 sec
 sbc zt
b7: sta zy,x
b8: lda zstep          ; the next ball's places are 64 on
 clc
 adc #64
 sta zstep
 bcc b9
 inc zptr+1
 inc zpt2+1
b9: inx
 cpx #8
 bne b1
 dec zptr+1
 dec zptr+1
 dec zpt2+1
 dec zpt2+1
 rts

; ---- the large letters ----

scroll: lda zfine
 sec
 sbc #4
 sta zfine
 bcs s1
 lda #4
 sta zfine
 jsr shift
s1: rts

shift: ldx #0
s2: {shift}
 inx
 cpx #39
 beq s3
 jmp s2
s3: lda zmask
 bne s4
 jsr letter
s4: ldy #0
 ldx #0
s5: lda (zchr),y
 and zmask
 beq s6
 lda #65
 bne s7
s6: lda #32
s7: sta zt
 lda bandl,y
 sta s8+1
 lda bandh,y
 sta s8+2
 lda zt
s8: sta $0600
 iny
 cpy #8
 bne s5
 lsr zmask
 rts

letter: ldy #0         ; the next sign
 lda (zsay),y
 cmp #255
 bne e2
 lda zown             ; from the beginning again
 bne e1
 lda #<words
 sta zsay
 lda #>words
 sta zsay+1
 jmp letter
e1: lda #<typed
 sta zsay
 lda #>typed
 sta zsay+1
 lda #32
 bne e3
e2: inc zsay
 bne e3
 inc zsay+1
e3: ldy #0
 sty zchr+1
 asl
 rol zchr+1
 asl
 rol zchr+1
 asl
 rol zchr+1
 sta zchr
 lda zchr+1
 clc
 adc #$20
 sta zchr+1
 lda #$80
 sta zmask
 rts

; ---- what is typed ----

keys: lda #0
 sta zkey
 ldx #7
k1: lda lines,x
 sta $dc00
 lda $dc01
 eor #$ff
 beq k4
 ldy #7
k2: asl
 bcs k3
 dey
 bpl k2
k3: sty zt
 txa
 asl
 asl
 asl
 ora zt
 tay
 lda signs,y
 beq k4
 sta zkey
k4: dex
 bpl k1
 lda zkey
 cmp zold
 beq k9
 sta zold
 cmp #0
 beq k9
 cmp #255             ; the delete key
 beq k7
 cmp #254             ; Return: our own words again
 beq k8
 ldx zown
 bne k5
 cmp #32
 beq k9
 ldx #0               ; the first letter: from here on it is yours
 stx zlen
 inc zown
 ldx #<typed
 stx zsay
 ldx #>typed
 stx zsay+1
k5: ldx zlen
 cpx #60
 beq k9
 sta typed,x
 inx
 stx zlen
k6: lda #255
 sta typed,x
 rts
k7: ldx zlen
 beq k9
 dex
 stx zlen
 beq k8
 cpx zsay             ; not past the end
 bcs k6
 stx zsay
 jmp k6
k8: lda #0
 sta zown
 sta zlen
 lda #<words
 sta zsay
 lda #>words
 sta zsay+1
k9: rts

; ---- the interrupt: three a picture ----

irq: pha
 txa
 pha
 tya
 pha
 lda #$ff
 sta $d019
 lda $d012
 cmp #240
 bcs i1
 cmp #220
 bcs i0
 ldx #6
i2: dex
 bne i2
 lda zfine            ; the large letters
 sta $d016
 lda #234
 sta $d012
 bne i9
i0: ldx #6
i3: dex
 bne i3
 lda #8               ; and the line under them
 sta $d016
 lda #250
 sta $d012
 bne i9
i1: lda #8
 sta $d016
 lda #168
 sta $d012
 ldx #7
 ldy #14
j1: lda zx,x
 asl
 sta $d000,y
 rol zcol
 lda zy,x
 sta $d001,y
 dey
 dey
 dex
 bpl j1
 lda zcol
 sta $d010
 jsr sound
 inc zframe
i9: pla
 tay
 pla
 tax
 pla
nmi: rti

lines: .byte 254,253,251,247,239,223,191,127
signs: {signs}
shapes: .byte {shapes}
dancex: .byte 32,56,32,56,104,128,104,128
dancey: .byte 78,78,120,120,78,78,120,120
tint: .byte 1,7,3,13,1,7,3,13
bandl: {bandl}
bandh: {bandh}
thint: {hint}
words: {words}
 .byte 255
{player}
sky: {sky}
tiles: {tiles}
 .org ${at}
{sprites}
{tables}
