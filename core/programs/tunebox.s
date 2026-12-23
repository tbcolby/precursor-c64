; TUNE BOX: seven tunes, and a piano roll of what the three voices play.

zframe = $10
zseen  = $11
ztune  = $12
zkey   = $13        ; what was down last time
zv     = $14
zc     = $15
zscr   = $16        ; pointers: letters and colours
zcol   = $18
zcode  = $1a
ztint  = $1b
new    = $0400+40*{lastrow}

 sei
 cld
 ldx #$ff
 txs
 lda #$7f
 sta $dc0d
 lda $dc0d
 lda #0
 sta $d011
 sta $d015
 sta $d020
 sta $d021
 sta ztune
 sta zseen
 sta zframe
 lda #1
 sta zkey
 lda #$33            ; letters from the machine's own font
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
 lda #$ff
 sta $dc02
 lda #0
 sta $dc03
 ldx #0
c2: lda #32
 sta $0400,x
 sta $0500,x
 sta $0600,x
 sta $0700,x
 lda #15
 sta $d800,x
 sta $d900,x
 sta $da00,x
 sta $db00,x
 inx
 bne c2
 ldx #39
c3: lda head,x
 sta $0400,x
 lda #3
 sta $d800,x
 lda hint,x
 sta $07c0,x
 lda #14
 sta $dbc0,x
 lda #1
 sta $d850,x
 dex
 bpl c3
 jsr keys
 lda #0
 jsr begin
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
 jsr ask
 lda zloops          ; three times round is enough
 cmp #3
 bcc f1
 jsr after
f1: lda zstp           ; a new step?
 cmp zspd
 bne frame
 jsr roll
 jsr keys
 ldx #2
f2: stx zv
 jsr draw
 ldx zv
 dex
 bpl f2
 jmp frame

after: ldx ztune
 inx
 cpx #{count}
 bcc begin2
 ldx #0
begin2: txa
begin: sta ztune
 jsr song
 lda ztune           ; its name, 24 letters
 asl
 asl
 asl
 sta zv
 asl
 clc
 adc zv
 tax
 ldy #0
b1: lda names,x
 sta $0458,y
 inx
 iny
 cpy #24
 bne b1
 rts

; Keys 1 to 7 pick a tune, any other the next.
ask: ldx #{lastkey}
a1: lda kcol,x
 sta $dc00
 lda $dc01
 and kbit,x
 beq a2
 dex
 bpl a1
 lda #0
 sta $dc00
 lda $dc01
 cmp #$ff
 beq a3
 ldx #99
a2: lda zkey
 bne a4
 inc zkey
 cpx #99
 beq after
 txa
 jmp begin
a3: lda #0
 sta zkey
a4: rts

; The roll goes up a line, and its last line is empty.
roll: ldx #39
r1:
{shift1}
 dex
 bmi r2
 jmp r1
r2: ldx #39
r3:
{shift2}
 lda line,x
 sta new,x
 lda #11
 sta new+$d400,x
 dex
 bmi r4
 jmp r3
r4: rts

; The piano with nothing pressed.
keys: ldx #39
k1: lda piano,x
 sta new+40,x
 lda piano2,x
 sta new+80,x
 lda #15
 sta new+$d428,x
 sta new+$d450,x
 dex
 bpl k1
 rts

; Voice X: its note on the roll and on the piano.
draw: lda zmute,x
 bne d9
 lda znote,x
 sec
 sbc #24
d1: bpl d2
 clc
 adc #12
 jmp d1
d2: cmp #40
 bcc d3
 sbc #12
 jmp d2
d3: tay
 lda zage,x
 cmp #2
 lda begins,x
 bcc d4
 lda holds,x         ; still the same note
d4: sta new,y
 lda tint,x
 sta new+$d400,y
 sta new+$d428,y
 lda piano,y
 clc
 adc #4              ; the pressed picture of that key
 sta new+40,y
 cmp #72             ; a white one: its lower end too
 bne d9
 lda #75
 sta new+80,y
 lda tint,x
 sta new+$d450,y
d9: rts

irq: pha
 txa
 pha
 tya
 pha
 jsr sound
 inc zframe
 lda #$ff
 sta $d019
 pla
 tay
 pla
 tax
 pla
nmi: rti

begins: .byte 64,65,66
holds: .byte 67,67,67
tint: .byte 7,10,13
kcol: .byte $7f,$7f,$fd,$fd,$fb,$fb,$f7
kbit: .byte 1,8,1,8,1,8,1
head: {head}
hint: {hint}
line: {line}
piano: {piano}
piano2: {piano2}
names: {names}
tiles: {tiles}
 .org $2800
{player}
