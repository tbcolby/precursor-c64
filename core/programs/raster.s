; RASTER: what the video chip can do when it is told line by line.
;
; Line 57: a bitmap mode, and a new background colour on each of 64 lines.
; Then letters again and eight sprites, used three times over. Line 232: one
; row of letters that scrolls by pixels.

zframe = $10
zseen  = $11
zt     = $12
zpos   = $13
zpart  = $14        ; which part of the screen the next interrupt is for
zfine  = $15
ztext  = $16        ; pointer
zi     = $18
zj     = $19
zm     = $1a
bars   = $c000
bx     = $c080      ; 24 places, low bytes
by     = $c0a0
bm     = $c0c0      ; 3 bytes of high bits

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
 sta $d017
 sta $d01b
 sta $d01c
 sta $d01d
 lda #$33            ; letters from the machine's own font, at $3800
 sta $01
 ldx #0
c1: lda $d000,x
 sta $3800,x
 lda $d100,x
 sta $3900,x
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
 ldx #0
c2: lda #1
 sta $d800,x
 sta $d900,x
 sta $da00,x
 sta $db00,x
 lda #32
 sta $0400,x
 sta $0500,x
 sta $0600,x
 sta $0700,x
 lda #0
 sta bars,x
 inx
 bne c2
 ldx #7
c3: lda #1
 sta $d027,x
 lda #$c0
 sta $07f8,x
 dex
 bpl c3
 lda #$1e
 sta $d018
 lda #0
 sta zframe
 sta zseen
 sta zpart
 sta zfine
 sta zpos
 jsr again
 jsr move
 lda #57
 sta $d012
 lda #$1b
 sta $d011
 lda #1
 sta $d01a
 lda #$ff
 sta $d019
 cli

frame: lda zframe
 cmp zseen
 beq frame
 sta zseen
 jsr text
 jsr stripes
 jsr move
 jmp frame

; The text: two pixels a frame, a letter every four.
text: lda zfine
 clc
 adc #2
 cmp #8
 bcs x1
 sta zfine
 rts
x1: lda #0
 sta zfine
 tax
x2: lda $0799,x
 sta $0798,x
 inx
 cpx #39
 bne x2
 ldy #0
 lda (ztext),y
 bne x3
 jsr again
 lda #32
x3: sta $0798+39
 inc ztext
 bne x4
 inc ztext+1
x4: rts
again: lda #<words
 sta ztext
 lda #>words
 sta ztext+1
 rts

; Three bars that swing up and down, each its own way.
stripes: ldx #63
 lda #0
s1: sta bars,x
 dex
 bpl s1
 inc zpos
 lda zpos
 jsr bar
 lda zpos
 asl
 clc
 adc #85
 jsr bar
 lda zpos
 clc
 adc zpos
 adc zpos
 adc #170
bar: tay
 lda sin,y           ; 0 to 48
 tax
 ldy #0
s2: lda shades,y
 beq s3
 sta bars,x
s3: inx
 iny
 cpy #15
 bne s2
 rts

; Places of the 24 balls.
move: ldx #23
m1: txa
 and #7
 sta zi
 txa
 lsr
 lsr
 lsr
 sta zj
 tay
 lda zpos
 clc
 adc turn,y
 ldy zi
 clc
 adc phase,y
 tay
 lda sin,y           ; across
 ldy zi
 clc
 adc place,y
 sta bx,x
 lda #0
 adc high,y
 lsr
 rol zm              ; the ninth bit, from ball 7 down to ball 0
 ldy zj
 lda zm
 sta bm,y
 lda zpos
 asl
 ldy zi
 adc phase,y
 tay
 lda sin,y           ; and a little up and down
 lsr
 lsr
 lsr
 lsr
 ldy zj
 clc
 adc rowy,y
 sta by,x
 dex
 bpl m1
 rts

irq: pha
 txa
 pha
 tya
 pha
 ldx zpart
 beq colours
 cpx #3
 bcc again8
 beq i5
 lda #8              ; line 245: the end
 sta $d016
 lda #0
 sta zpart
 inc zframe
 lda #57
 bne i9
i5: lda #7             ; line 232: the text
 sec
 sbc zfine
 sta $d016
 inc zpart
 lda #245
 bne i9

colours: lda #$3b
 sta $d011
 lda #$18
 sta $d016
 lda #0
 ldx #0
 ldy $d012
i1: cpy $d012         ; wait for the next line
 beq i1
 nop                 ; and until this one is under way
 nop
 nop
 nop
 sta $d021
 lda bars,x
 iny
 inx
 cpx #65
 bne i1
i2: cpy $d012
 beq i2
 lda #$1b
 sta $d011
 lda #8
 sta $d016
 lda #0
 sta $d021
 ldx #0
again8: jsr eight
 inc zpart
 ldx zpart
 lda lines,x
i9: sta $d012
 lda #$ff
 sta $d019
 pla
 tay
 pla
 tax
 pla
nmi: rti

; All eight sprites for row X.
eight: lda bm,x
 sta $d010
 ldy eighth,x
{eight}
 lda #255
 sta $d015
 rts

shades: .byte 11,11,12,12,15,15,1,1,1,15,15,12,12,11,11
lines: .byte 0,154,183,232
eighth: .byte 0,8,16
rowy: .byte 129,158,187
turn: .byte 0,85,170
phase: .byte 0,13,26,39,52,65,78,91
place: .byte 26,60,94,128,162,196,230,8
high: .byte 0,0,0,0,0,0,0,1
words: {words}
 .byte 0
sin: {sin}
 .org $3000
{sprites}
