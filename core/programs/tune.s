; A TUNE THAT PLAYS BY ITSELF. The app's tune screen writes into the memory from
; $1000 on while this runs, and saves all of it as a program.
;
; A part is a page: 32 steps for each voice, then the sound of each step. A step
; is 0 (nothing new), 1 to 96 (a note, 1 is the lowest C) or 255 (let go).

zframe = $10
zseen  = $11
zkey   = $12
zpart  = $13        ; what is played next: part, step, place in the order
zrow   = $14
zord   = $15
zonly  = $16        ; one part over and over
znowp  = $17        ; what sounds now
znow   = $18
zshown = $19
zprev  = $1a        ; frames that a note tried out still has
zv     = $1b
zcol   = $1c
zline  = $1d
ztint  = $1e
zq     = $20        ; pointers
zscr   = $22
zcl    = $24
zch    = $26
znowo  = $27
order  = $1000      ; numbers of parts
sign   = $1040
speed  = $1048
volume = $1049      ; and which way the filter lets through
route  = $104a
cutoff = $104b
sweep  = $104c
loop   = $104d
count  = $104e
cmd    = $1050      ; from the tune screen: 1 play from, 2 stop, 3 try a note, 4 play a part
arg    = $1051
title  = $1060
parts  = $1100
zsp   = $c0         ; pointer
zson  = $c2         ; a tune is on
zstp  = $c3         ; frames to the next step
zspd  = $c4         ; frames in a step
zso   = $c5         ; where the voice's registers are: 0, 7, 14
ztm   = $c6
ztn   = $c7
zsc   = $c8         ; frames, for what sways: low and high
zbase = $c9
zcut  = $ca         ; the filter
zdep  = $cb
; for each voice
zpl   = $cc         ; in its pattern
zph   = $cf
zol   = $d2         ; its order list
zoh   = $d5
zoi   = $d8
zdur  = $db
zcnt  = $de
zins  = $e1
znote = $e4
ztr   = $e7
zage  = $ea         ; frames since the note began
zmute = $ed         ; not 0: silent until the next note
zfxt  = $f0         ; frames an effect still has
zfxl  = $f3
zfxh  = $f6
zloops = $f9        ; how often voice 1 came to the end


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
 sta $d020
 sta $d021
 sta $d017
 ldx #$10
i1: sta $00,x
 inx
 bne i1
 ldx #24
i2: sta $d400,x
 dex
 bpl i2
 sta cmd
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
 lda #$15
 sta $d018
 ldx #0
i3: lda #32
 sta $0400,x
 sta $0500,x
 sta $0600,x
 sta $06e8,x
 inx
 bne i3
 ldx #39
i4: lda foot,x
 sta $07c0,x
 lda #12
 sta $dbc0,x
 lda #1
 sta $d828,x
 lda #11
 sta $d850,x
 dex
 bpl i4
 ldx #62              ; the line that goes along
 lda #0
i5: sta $0340,x
 dex
 bpl i5
 ldx #60
 lda #$c0
i6: sta $0340,x
 dex
 dex
 dex
 bpl i6
 ldx #3
i7: lda #$0d
 sta $07f8,x
 lda #14
 sta $d027,x
 dex
 bpl i7
 lda #$ff
 sta $d017
 sta $d01b
 lda #74
 sta $d001
 lda #116
 sta $d003
 lda #158
 sta $d005
 lda #200
 sta $d007
 lda #$ff
 sta zshown
 lda #1
 sta zmute
 sta zmute+1
 sta zmute+2
 sta zkey
 lda #1
 sta cmd
 lda #0
 sta arg
 sta arg+1
 lda #250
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
 jsr name
 jsr head
 jsr key
 lda znowp
 cmp zshown
 beq f1
 sta zshown
 jsr draw
f1: jmp frame

; The name in the middle, and the line where the music is.
name: ldx #23
n1: lda title,x
 sta $0430,x
 dex
 bpl n1
 rts

head: lda znow
 asl
 asl
 asl
 clc
 adc #56
 ldy #0
 bcc h1
 ldy #15
h1: sta $d000
 sta $d002
 sta $d004
 sta $d006
 sty $d010
 ldy #0
 lda zson
 beq h2
 ldy #15
h2: sty $d015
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
 ldx #2
 lda zson
 bne k2
 ldx #1
 lda znowo
 sta arg
 lda #0
 sta arg+1
k2: stx cmd
k1: rts

; The part that sounds now: each voice has six lines, a block for a note and a
; line while it lasts.
draw: lda #32
 ldx #0
d1: sta $0478,x
 sta $0578,x
 sta $0678,x
 inx
 bne d1
 lda znowp
 clc
 adc #>parts
 sta zq+1
 lda #0
 sta zq
 sta zv
d2: lda #0
 sta zline
 sta zcol
d3: ldx zv
 lda vofs,x
 clc
 adc zcol
 tay
 lda (zq),y
 beq d6
 cmp #255
 bne d4
 lda #0
 sta zline
 beq d8
d4: sec
 sbc #1
d5: cmp #12           ; how high in its octave
 bcc d5b
 sbc #12
 jmp d5
d5b: lsr
 eor #255
 clc
 adc bands,x
 sta zline
 tya
 clc
 adc #96
 tay
 lda (zq),y
 tax
 lda tints,x
 sta ztint
 lda #160
 bne d7
d6: lda zline
 beq d8
 lda #64
d7: sta zch
 ldx zline
 lda rowl,x
 sta zscr
 sta zcl
 lda rowh,x
 sta zscr+1
 clc
 adc #$d4
 sta zcl+1
 ldy zcol
 lda zch
 sta (zscr),y
 lda ztint
 sta (zcl),y
d8: inc zcol
 lda zcol
 cmp #32
 bne d3
 inc zv
 lda zv
 cmp #3
 bne d2
 rts

irq: pha
 txa
 pha
 tya
 pha
 jsr play
 inc zframe
 lda #$ff
 sta $d019
 pla
 tay
 pla
 tax
 pla
nmi: rti

play: inc zsc
 ldy cmd
 beq p3
 lda #0
 sta cmd
 dey
 bne p1
 sty zonly            ; from a place in the order
 lda arg
 sta zord
 jsr fetch
 jmp p2
p1: dey
 bne p1b
 jsr quiet            ; stop
 jmp p3
p1b: dey
 bne p1c
 ldx arg              ; a note
 lda arg+1
 sta znote,x
 lda arg+2
 asl
 asl
 asl
 sta zins,x
 lda #0
 sta zage,x
 sta zmute,x
 lda #22
 sta zprev
 jmp p3
p1c: lda #1
 sta zonly
 lda arg
 sta zpart
p2: lda arg+1
 sta zrow
 lda #1
 sta zstp
 sta zson
p3: lda zson
 beq p4
 dec zstp
 bne p6
 lda speed
 sta zstp
 jsr row
 jmp p6
p4: lda zprev
 beq p6
 dec zprev
 bne p6
 jsr quiet
p6: ldx #2
p7: lda offs,x
 sta zso
 lda zmute,x
 bne p8
 jsr tone
p8: dex
 bpl p7
 lda volume
 sta $d418
 lda route
 sta $d417
 lda zsc              ; the filter goes up and down once in 256 frames
 bpl p9
 eor #255
p9: lsr
 lsr
 ldy sweep
 beq pc
pa: dey
 beq pb
 lsr
 jmp pa
pc: lda #0
pb: clc
 adc cutoff
 sta $d416
 rts

quiet: lda #0
 sta zson
 sta zprev
 ldx #2
q1: jsr off
 dex
 bpl q1
 rts

; Voice X lets go.
off: lda offs,x
 sta zso
 ldy zins,x
 lda instr+2,y
 ldy zso
 sta $d404,y
 lda #1
 sta zmute,x
 rts

row: lda zpart
 sta znowp
 clc
 adc #>parts
 sta zsp+1
 lda #0
 sta zsp
 lda zord
 sta znowo
 ldx #2
w1: lda vofs,x
 clc
 adc zrow
 tay
 lda (zsp),y
 beq w3
 cmp #255
 bne w2
 jsr off
 jmp w3
w2: sec
 sbc #1
 sta znote,x
 tya
 clc
 adc #96
 tay
 lda (zsp),y
 asl
 asl
 asl
 sta zins,x
 lda #0
 sta zage,x
 sta zmute,x
w3: dex
 bpl w1
 lda zrow
 sta znow
 clc
 adc #1
 and #31
 sta zrow
 bne w4
 lda zonly
 bne w4
 inc zord
 jsr fetch
w4: rts

fetch: ldx zord
 cpx count
 bcc fe1
 inc zloops
 ldx loop
 stx zord
fe1: lda order,x
 sta zpart
 rts

; One frame of a note.
tone: ldy zins,x
 lda zage,x
 bne tn2
 lda instr,y         ; its first frame
 pha
 lda instr+1,y
 pha
 lda instr+2,y
 ldy zso
 sta $d404,y         ; the gate has to close before it can open
 pla
 sta $d406,y
 pla
 sta $d405,y
 ldy zins,x
 lda instr+7,y       ; a click to begin with?
 beq tn2
 ldy zso
 sta $d404,y
 lda #$38
 sta $d401,y
 inc zage,x
 rts
tn2: lda instr+2,y
 ora #1
 sta ztm
 lda zsc              ; the pulse sways
 asl
 bcc tn3
 eor #255
tn3: pha
 lda instr+3,y
 ldy zso
 sta $d403,y
 pla
 sta $d402,y
 lda ztm
 sta $d404,y
 ldy zins,x
 lda zage,x          ; the chord, a note a frame
 and #3
 clc
 adc instr+4,y
 tay
 lda chords,y
 clc
 adc znote,x
 tay
 lda fql,y
 sta ztm
 lda fqh,y
 sta ztn
 ldy zins,x
 lda instr+6,y       ; a drum falls
 beq tn5
 lda zage,x
 eor #255
 sec
 adc ztn
 bcs tn4
 lda #1
tn4: cmp #0
 bne tn4b
 lda #1
tn4b: sta ztn
tn5: lda instr+5,y    ; a long note trembles
 beq tn7
 lda zage,x
 cmp #14
 bcc tn7
 and #7
 tay
 lda ztn
 lsr
 lsr
 clc
 adc #1
 sty zsp
 cpy #4
 bcc tn6
 asl                 ; up for four frames
 asl
 adc ztm
 sta ztm
 bcc tn7
 inc ztn
 bne tn7
tn6: asl
 asl
 eor #255
 sec
 adc ztm
 sta ztm
 bcs tn7
 dec ztn
tn7: ldy zso
 lda ztm
 sta $d400,y
 lda ztn
 sta $d401,y
 inc zage,x
 bne tn8
 lda #192
 sta zage,x
tn8: rts

offs: .byte 0,7,14

vofs: .byte 0,32,64
bands: .byte 9,16,23
rowl: {rowl}
rowh: {rowh}
tints: {tints}
foot: {foot}
{tables}
 .org $1000
{data}
