; NO EDGES: a sea that goes on past the edges of the picture.
;
; Where sprites are, the border is told to begin just after it should have, in one
; cycle on each of 171 lines, so it never does. All eight sprites are used four
; times over and take 17 of the 63 cycles; what is left is filled to the cycle by
; a table made in pictures.py. Between the four rows there is nothing to hide, and
; the border just has the colour of the paper. For even lines there must be no rows
; of letters: the chip is off when it decides about them, on line 48, and on when
; it opens the window, on line 51.

zframe = $10
zseen  = $11
zptr   = $12
zm     = $14
zflow    = $15
zkey   = $16
zedge  = $17        ; 8: open. 9: one more, so that taking one away doesn't matter
zrsel  = $18        ; the same for top and bottom
ztext  = $19
zbit   = $1b
zpaper = $1d        ; $d018 and this is where the colour of the paper goes too:
                    ; the border's, or nowhere if the border is to be seen
zi     = $1c
zg     = $20        ; the next letter
font   = $3e00       ; to $3fff, the last byte of which fills the picture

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
 sta $d01b
 sta $d01c
 sta $3fff
 sta zframe
 sta zseen
 sta zbit
 lda #$33            ; letters from the machine's own font
 sta $01
 ldx #0
c1: lda $d000,x
 sta font,x
 lda $d100,x
 sta font+$100,x
 inx
 bne c1
 lda #$35
 sta $01
 lda #0
 sta $3fff
 lda #1
 sta zkey
 lda #8
 sta zedge
 sta zpaper
 lda #$13
 sta zrsel
 lda #<nmi
 sta $fffa
 lda #>nmi
 sta $fffb
 lda #<words
 sta ztext
 lda #>words
 sta ztext+1
 lda #255
 sta $d017
 sta $d01d
 jsr move
 jsr first
 lda #tnsun
 jsr song
 jsr arm
 lda #1
 sta $d01a
 lda #$ff
 sta $d019
 sta $d015
 cli

frame: lda zframe
 cmp zseen
 beq frame
 sta zseen
 jsr move            ; these are done before the picture begins
 jsr sky
 jsr flap
 jsr scroll
 jsr drift           ; this can wait
 jsr key
 jmp frame

; The sky at the top. The beam is far below what can be seen now.
sky: lda #6
 sta $d021
 ldx zedge
 cpx #8
 beq s1
 lda #0
s1: sta $d020
 rts

key: lda #$7f         ; Space
 sta $dc00
 lda $dc01
 and #$10
 cmp zkey
 beq k1
 sta zkey
 cmp #0
 bne k1
 lda zedge
 eor #1
 sta zedge
 lda zpaper
 eor #$2f
 sta zpaper
 lda zrsel
 eor #8
 sta zrsel
k1: rts

; ---- the picture ----

arm: lda #<irq1
 sta $fffe
 lda #>irq1
 sta $ffff
 lda #50
 sta $d012
 rts

; Line 50, give or take an instruction. The next one comes while nothing but
; two-cycle instructions run, which leaves one cycle of doubt.
irq1: pha
 txa
 pha
 tya
 pha
 lda #$1b
 sta $d011
 lda #52
 sta $d012
 lda #<irq2
 sta $fffe
 lda #>irq2
 sta $ffff
 lda #$ff
 sta $d019
 tsx
 stx zflow
 cli
{idle}
 .org $0a00          ; a branch into another page would take a cycle more
irq2: ldx zflow
 txs
 ldx #{wait}
j1: dex
 bne j1
{trim}
 lda $d012           ; read as the line changes: if it is the same, wait one more
 cmp $d012
 beq j2
j2: lda zedge
 sta $d016
 lda #{top}           ; not before now: line 311 looks like 55 to a sprite
 sta $d001
 sta $d003
 sta $d005
 sta $d007
 sta $d009
 sta $d00b
 sta $d00d
 sta $d00f
 ldx #{wait2}
j3: dex
 bne j3
{trim2}
{region}
 inc $d016
 lda #0              ; the bottom of the sea
 sta $d020
 sta $d021
 lda #$0b
 sta $d011
 lda #$ff
 sta $d019
 inc zframe
 jsr arm
 jsr first
 jsr sound
 pla
 tay
 pla
 tax
 pla
nmi: rti

; ---- what moves ----

; Everything that floats together is a group, at a place from 0 to 479.
drift: ldx #{groups}-1
d1: lda gf,x
 clc
 adc gsl,x
 sta gf,x
 lda gl,x
 adc gsm,x
 sta gl,x
 lda gh,x
 adc gsh,x
 sta gh,x
 bpl d2
 lda gl,x            ; out on the left, in on the right
 clc
 adc #<480
 sta gl,x
 lda gh,x
 adc #>480
 sta gh,x
 bne d3
d2: beq d3
 lda gl,x
 cmp #<480
 bcc d3
 sbc #<480
 sta gl,x
 lda #0
 sta gh,x
d3: dex
 bpl d1
 rts

; Wings and tails.
flap: lda zframe
 lsr
 lsr
 lsr
 and #1
 sta zm
{flaps}
 rts

; The words at the bottom: every dot of 24 letters, one place to the left.
scroll: dec zbit
 bpl r1
 lda #7
 sta zbit
r2: ldy #0
 lda (ztext),y
 bne r3
 lda #<words
 sta ztext
 lda #>words
 sta ztext+1
 bne r2
r3: ldx #0
 stx zptr+1
 asl
 asl
 rol zptr+1
 asl
 rol zptr+1
 sta zptr
 lda zptr+1
 clc
 adc #>font
 sta zptr+1
 ldy #7
r4: lda (zptr),y
 sta zg,y
 dey
 bpl r4
 inc ztext
 bne r1
 inc ztext+1
r1:
{rolls}
 rts

move: ldy #0
{moves}
 rts

first:
{first}
 rts

{gtabs}
words: {words}
 .byte 0
 .org $2f00
places: {places}
 .org $3200
highs: {highs}
 .org $3480
{sprites}
strip: .byte 0       ; eight sprites of words
 .org $4000
{player}
