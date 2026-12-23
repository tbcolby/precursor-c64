; ---- the sound: a tune on up to three voices, and effects over it ----
;
;  lda #n, jsr song     start tune n      jsr hush    stop it
;  lda #n, jsr effect   play effect n     jsr sound   once a frame
;
; They all keep X and Y, but for sound. $c0 to $ff are the player's.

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

song: php
 sei
 pha
 txa
 pha
 tya
 pha
 ldx #24             ; quiet first
 lda #0
so1: sta $d400,x
 dex
 bpl so1
 ldx #63
so2: sta $c0,x
 dex
 bpl so2
 tsx
 lda $0103,x         ; the number it was called with
 asl
 asl
 asl
 asl
 tax
 lda songs,x
 sta zspd
 lda #1
 sta zstp
 lda songs+1,x
 sta $d418
 lda songs+2,x
 sta $d417
 lda songs+3,x
 sta zbase
 lda songs+4,x
 sta zdep
 ldy #0
so3: lda songs+5,x
 sta zol,y
 lda songs+8,x
 sta zoh,y
 inx
 iny
 cpy #3
 bne so3
 ldx #2
so4: lda #1
 sta zcnt,x
 sta zdur,x
 sta zmute,x
 jsr order
 dex
 bpl so4
 lda #1
 sta zson
 pla
 tay
 pla
 tax
 pla
 plp
 rts

hush: php
 sei
 lda #0
 sta zson
 sta $d404
 sta $d40b
 sta $d412
 sta zfxt
 sta zfxt+1
 sta zfxt+2
 plp
 rts

effect: php
 sei
 sta ztm
 txa
 pha
 tya
 pha
 ldy ztm
 ldx fxvoice,y
 lda fxlen,y
 sta zfxt,x
 lda fxlo,y
 sta zfxl,x
 lda fxhi,y
 sta zfxh,x
 lda offs,x
 tax
 lda #0
 sta $d404,x
 sta $d402,x
 lda fxad,y
 sta $d405,x
 lda fxsr,y
 sta $d406,x
 lda fxpw,y
 sta $d403,x
 lda zson
 bne ef1
 lda #15
 sta $d418
 lda #0
 sta $d417
ef1: pla
 tay
 pla
 tax
 plp
 rts

sound: lda zson
 beq sn3
 inc zsc
 dec zstp
 bne sn3
 lda zspd
 sta zstp
 ldx #2
sn1: dec zcnt,x
 bne sn2
 jsr more
sn2: dex
 bpl sn1
sn3: ldx #2
sn4: lda offs,x
 sta zso
 lda zfxt,x
 beq sn5
 jsr fxstep
 jmp sn6
sn5: lda zson
 beq sn6
 lda zmute,x
 bne sn6
 jsr tone
sn6: dex
 bpl sn4
 lda zson
 beq sn8
 lda zsc              ; the filter goes up and down once in 256 frames
 bpl sn7
 eor #255
sn7: lsr
 lsr
 ldy zdep
 beq sn9
sna: dey
 beq sn9
 lsr
 jmp sna
sn9: ldy zdep
 bne snb
 lda #0
snb: clc
 adc zbase
 sta $d416
sn8: rts

; One frame of an effect: control byte, pitch low and high.
fxstep: lda zfxl,x
 sta zsp
 lda zfxh,x
 sta zsp+1
 ldy #2
 lda (zsp),y
 pha
 dey
 lda (zsp),y
 pha
 dey
 lda (zsp),y
 ldy zso
 sta $d404,y
 pla
 sta $d400,y
 pla
 sta $d401,y
 lda zfxl,x
 clc
 adc #3
 sta zfxl,x
 bcc fs1
 inc zfxh,x
fs1: dec zfxt,x
 bne fs2
 lda #1              ; the tune comes back with its next note
 sta zmute,x
fs2: rts

; What comes next in voice X's pattern.
more: lda zpl,x
 sta zsp
 lda zph,x
 sta zsp+1
nx0: ldy #0
nx1: lda (zsp),y
 iny
 cmp #255
 beq nx7
 cmp #$a0
 bcs nx5
 cmp #$80
 bcs nx4
 cmp #$61
 beq nx3             ; hold
 bcs nx3
 cmp #$60
 beq nx2
 clc
 adc ztr,x
 sta znote,x
 lda #0
 sta zage,x
 sta zmute,x
 beq nx3
nx2: lda offs,x       ; rest: let go
 sta zso
 sty ztm
 ldy zins,x
 lda instr+2,y
 ldy zso
 sta $d404,y
 ldy ztm
 lda #1
 sta zmute,x
nx3: tya
 clc
 adc zsp
 sta zpl,x
 lda zsp+1
 adc #0
 sta zph,x
 lda zdur,x
 sta zcnt,x
 rts
nx4: and #$1f
 clc
 adc #1
 sta zdur,x
 bne nx1
nx5: and #$1f
 asl
 asl
 asl
 sta zins,x
 jmp nx1
nx7: jsr order
 jmp more

; The next pattern of voice X, from its order list.
order: lda zol,x
 sta zsp
 lda zoh,x
 sta zsp+1
 ldy zoi,x
or1: lda (zsp),y
 iny
 cmp #255
 bne or2
 cpx #0
 bne or0
 inc zloops
or0:
 lda (zsp),y
 tay
 jmp or1
or2: cmp #$c0
 bcc or3
 sbc #$d0
 sta ztr,x
 jmp or1
or3: sty zoi,x
 tay
 lda patl,y
 sta zpl,x
 lda path,y
 sta zph,x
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
