#!/usr/bin/env python3
"""The built-in C64 programs, all original, and the tiny 6502 assembler that builds them.

    python3 core/programs/build.py      # writes every .prg

Some programs have their source in .s files next to this one (rooftops, swarm,
raster, tunebox, edges, tune); {name} in them is filled in with a table made here.

The .prg files are checked in, so building the app doesn't need Python. No
Commodore code or data is used.
"""
import math,os,re
OP={}
def o(m,**k):
    for a,c in k.items(): OP[(m,a)]=c
for m,b in dict(ora=0x01,**{'and':0x21},eor=0x41,adc=0x61,sta=0x81,lda=0xA1,cmp=0xC1,sbc=0xE1).items():
    o(m,zp=b+4,zpx=b+0x14,ab=b+0xC,abx=b+0x1C,aby=b+0x18,izy=b+0x10)
    if m!='sta': o(m,im=b+8)
o('ldx',im=0xA2,zp=0xA6,ab=0xAE,aby=0xBE);o('ldy',im=0xA0,zp=0xA4,ab=0xAC,abx=0xBC,zpx=0xB4)
o('stx',zp=0x86,ab=0x8E);o('sty',zp=0x84,ab=0x8C)
o('inc',zp=0xE6,ab=0xEE);o('dec',zp=0xC6,ab=0xCE);o('cpx',im=0xE0,zp=0xE4,ab=0xEC);o('cpy',im=0xC0,zp=0xC4,ab=0xCC)
o('asl',ac=0x0A,zp=6);o('lsr',ac=0x4A,zp=0x46);o('rol',ac=0x2A,zp=0x26);o('ror',ac=0x6A,zp=0x66)
o('asl',ab=0x0E,zpx=0x16,abx=0x1E);o('lsr',ab=0x4E,zpx=0x56);o('rol',ab=0x2E);o('ror',ab=0x6E);o('sty',zpx=0x94);o('stx',zpy=0x96);o('ldx',zpy=0xB6);o('inc',zpx=0xF6);o('dec',zpx=0xD6)
o('inc',abx=0xFE);o('dec',abx=0xDE);o('jmp',ab=0x4C);o('jsr',ab=0x20);o('bit',ab=0x2C,zp=0x24)
for m,c in dict(clc=0x18,sec=0x38,sei=0x78,cli=0x58,tax=0xAA,tay=0xA8,txa=0x8A,tya=0x98,inx=0xE8,iny=0xC8,dex=0xCA,dey=0x88,rts=0x60,pha=0x48,pla=0x68,nop=0xEA,rti=0x40,txs=0x9A,tsx=0xBA,cld=0xD8,php=0x08,plp=0x28).items(): o(m,imp=c)
BR=dict(bne=0xD0,beq=0xF0,bcc=0x90,bcs=0xB0,bpl=0x10,bmi=0x30)
def asm(src,org=0x0810):
    lab={}
    def ev(e,strict):
        e=e.strip()
        hi=e[0] if e[0] in '<>' else ''
        if hi: e=e[1:]
        x=re.sub(r'\$([0-9a-fA-F]+)',lambda m:str(int(m[1],16)),e)
        try: v=eval(x,{},lab)
        except NameError:
            if strict: raise
            v=0x1000
        return v&255 if hi=='<' else v>>8&255 if hi=='>' else v
    out=b""; far=[]
    for ps in (0,1):
        pc=org; out=bytearray()
        for ln in src.split('\n'):
            ln=ln.split(';')[0].strip()
            while True:
                m=re.match(r'(\w+):\s*',ln)
                if not m: break
                assert ps or m[1] not in lab,'twice: '+m[1]
                lab[m[1]]=pc; ln=ln[m.end():]
            if not ln: continue
            if '=' in ln and re.match(r'\w+\s*=',ln):
                k,v=ln.split('=',1); k=k.strip(); assert ps or lab.get(k) in (None,ev(v,ps)),'twice: '+k; lab[k.strip()]=ev(v,ps); continue
            p=ln.split(None,1); mn=p[0]; a=p[1].strip() if len(p)>1 else ''
            if mn=='.org':
                t=ev(a,ps); assert t>=pc,(ln,hex(pc)); ps and print('   ',hex(pc),'free up to',hex(t)); out+=bytes(t-pc); pc=t; continue
            if mn=='.byte':
                for q in a.split(','): out.append(ev(q,ps)&255); pc+=1
                continue
            if mn[0]=='j' and 'b'+mn[1:] in BR:   # jne, jeq...: a branch that reaches everywhere
                v=ev(a,ps); out+=bytes([BR['b'+mn[1:]]^0x20,3,0x4C,v&255,v>>8&255]); pc+=5; continue
            if mn in BR:
                d=ev(a,ps)-(pc+2)
                if ps and not -128<=d<128: far.append((ln,d))
                out+=bytes([BR[mn],d&255]); pc+=2; continue
            if a=='' : mode,v,n=('imp' if (mn,'imp') in OP else 'ac'),0,0
            elif a[0]=='#': mode,v,n='im',ev(a[1:],ps),1
            elif a.endswith('),y'): mode,v,n='izy',ev(a[1:-3],ps),1
            else:
                ix=''
                if a.endswith(',x') or a.endswith(',y'): ix=a[-1]; a=a[:-2]
                v=ev(a,ps); z=re.fullmatch(r'z\w+(\+\d+)?',a) and (mn,'zp'+ix) in OP
                mode,n=('zp'+ix,1) if z else ('ab'+ix,2)
            out.append(OP[(mn,mode)])
            if n==1:
                if ps: assert 0<=v<256,ln
                out.append(v&255)
            if n==2: out+=bytes([v&255,v>>8&255])
            pc+=1+n
    assert not far,far
    return bytes(out)
def source(name,**data):
    s=open(os.path.join(os.path.dirname(os.path.abspath(__file__)),name+'.s')).read()
    for k,v in data.items(): s=s.replace('{'+k+'}',v)
    return prg(s)
def art(text):
    """Pictures as rows of # and ., side by side or one after another, 24 wide: 64 bytes each."""
    rows=[r.strip() for r in text.strip().split('\n')]; out=[]
    for n in range(0,len(rows),21):
        for r in rows[n:n+21]:
            r=r.ljust(24,'.')[:24]; v=int(r.replace('#','1').replace('.','0'),2)
            out+=[v>>16,v>>8&255,v&255]
        out+=[0]*(64*(n//21+1)-len(out))
    return out
def grow(sprite):
    """A sprite's outline: every pixel next to one of its own."""
    g=[[sprite[y*3+x//8]>>(7-x%8)&1 for x in range(24)] for y in range(21)]; out=[]
    for y in range(21):
        v=0
        for x in range(24):
            v=v<<1|any(g[b][a] for b in range(max(0,y-1),min(21,y+2)) for a in range(max(0,x-1),min(24,x+2)))
        out+=[v>>16,v>>8&255,v&255]
    return out+[0]
def prg(src):
    # 2027 SYS2064
    b=bytes([0x0B,0x08,0xEB,0x07,0x9E])+b'2064'+bytes(3)
    b=b.ljust(15,b'\0')
    return b'\x01\x08'+b+asm(src)
def by(v): return '\n'.join('.byte '+','.join(str(int(x)) for x in v[i:i+16]) for i in range(0,len(v),16))
SIN=[round(63.5+63.5*math.sin(i*math.tau/256)) for i in range(256)]
# Colours that follow each other without a jump, blue to gold and back.
TINT=[c for c,n in ((6,6),(4,8),(14,18),(3,22),(13,16),(7,16),(10,14),(8,8),(2,6),(4,6),(14,8)) for _ in range(n)]
LV=[round(32-32*math.cos(i*math.tau*2/256)) for i in range(256)] # two bands across the range, 0..64
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)),'music.py')).read())
VSYNC='''
; An interrupt at line 250 of every frame plays the sound.
zframe = $bf
ticks: lda #$7f
 sta $dc0d
 lda $dc0d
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
 lda #250
 sta $d012
 lda #$1b
 sta $d011
 lda #1
 sta $d01a
 lda #$ff
 sta $d019
 cli
 rts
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
vsync: lda zframe
vs1: cmp zframe
 beq vs1
 rts
'''
plasma=prg('''
za=$10
zb=$11
zc=$12
zrow=$13
zd=$14
zt=$15
zpage=$16
zcol=$30
 sei
 lda #0
 sta $d020
 sta $d021
 ldx #0
c1: lda chars,x
 sta $2000,x
 lda chars+256,x
 sta $2100,x
 lda chars+512,x
 sta $2200,x
 inx
 bne c1
 lda #1
 ldx #0
c2: sta $d800,x
 sta $d900,x
 sta $da00,x
 sta $db00,x
 inx
 bne c2
 lda #0
 sta za
 sta zb
 sta zc
 sta zd
 lda #$34
 sta zpage
 jsr ticks
 lda #tnglass
 jsr song
frame:
 ldx #39
 ldy za
k1: tya
 clc
 adc #5
 tay
 lda sin,y
 sta zcol,x
 dex
 bpl k1
 ldx #39
 ldy zb
k2: tya
 sec
 sbc #9
 tay
 lda sin,y
 clc
 adc zcol,x
 sta zcol,x
 dex
 bpl k2
 lda #0
 sta st+1
 lda zpage
 sta st+2
 lda #0
 sta co2+1
 lda #$d8
 sta co2+2
 lda #25
 sta zrow
 lda zc
 sta zt
 lsr                 ; the colours drift past the waves
 lsr
 sta co+1
row: lda zt
 clc
 adc #7
 sta zt
 tay
 lda sin,y
 sta radd+1
 lda zrow
 asl
 asl
 asl
 clc
 adc zd
 tay
 lda sin,y
 clc
radd: adc #0
 lsr
 clc
 adc za
 sta ra2+1
 ldx #39
inner: lda zcol,x
 clc
ra2: adc #0
 tay
co: lda tint,y
co2: sta $d800,x
 lda lev,y
st: sta $3400,x
 dex
 bpl inner
 lda st+1
 clc
 adc #40
 sta st+1
 sta co2+1
 bcc nc
 inc st+2
 inc co2+2
nc: dec zrow
 bne row
 lda zpage   ; show the finished picture, draw the next on the other page
 cmp #$34
 beq show2
 lda #$18
 ldx #$34
 bne flip
show2: lda #$d8
 ldx #$04
flip: sta $d018
 stx zpage
 lda za
 clc
 adc #2
 sta za
 lda zb
 sec
 sbc #3
 sta zb
 inc zc
 lda zd
 clc
 adc #3
 sta zd
 jsr vsync
 jmp frame
sin: '''+by(SIN)+'''
lev: '''+by(LV)+VSYNC+player(['glass'])+'''
 .org $3800
tint: '''+by((TINT*4)[:512])+'''
chars: '''+by([255*([0,4,2,6,1,5,3,7][y]<round(l/8)) for l in range(65) for y in range(8)]+[0]*(768-520)))
def scr(t): return by([ord(c)-64 if c.isalpha() else ord(c) for c in t])
def glyph(rows): return [int(r.replace('.','0').replace('#','1'),2) for r in rows.split()]
# two curved wall tiles that always join up (Truchet tiles) and a thick diagonal pair
def truchet():
    a=[];b=[]
    for y in range(8):
        ra=rb=0
        for x in range(8):
            d=lambda cx,cy:abs(math.hypot(x+.5-cx,y+.5-cy)-4)<1.05
            if d(0,0) or d(8,8): ra|=128>>x
            if d(8,0) or d(0,8): rb|=128>>x
        a.append(ra);b.append(rb)
    return a+b
dia=[]
for s in (0,1):
    for y in range(8):
        r=0
        for x in range(8):
            u=x if s else 7-x
            if abs(u-y)<=1: r|=128>>x
        dia.append(r)
maze=prg('''
zlo=$10
zhi=$11
zx=$12
zsd=$13
zrx=$1f
zse=$14
zn=$15
zset=$16
 sei
 lda #0
 sta $d020
 sta $d021
 lda #0
 sta zbeat
 sta zlift
 lda #2
 sta zset
 lda #$18
 sta $d018
 ldx #31
c1: lda tiles,x
 sta $2000,x
 dex
 bpl c1
 ldx #7
 lda #0
cb: sta $2100,x
 dex
 bpl cb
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
 inx
 bne c2
 lda $d012
 ora #1
 sta zsd
 lda #$a7
 sta zse
 ldx #0              ; every line has its colour, and keeps it
c4: lda mazeco,x
 sta $d800,x
 lda mazeco+250,x
 sta $d8fa,x
 lda mazeco+500,x
 sta $d9f4,x
 lda mazeco+750,x
 sta $daee,x
 inx
 cpx #250
 bne c4
 lda #15
 sta $d418
 jsr ticks
fresh: lda #0
 sta zlo
 lda #4
 sta zhi
 lda #25
 sta zn
line: jsr fill
 lda zlo
 clc
 adc #40
 sta zlo
 bcc n1
 inc zhi
n1: dec zn
 bne line
roll: ldx #0      ; scroll everything up one line, then draw a new one at the bottom
r1: lda $0428,x
 sta $0400,x
 inx
 bne r1
r2: lda $0528,x
 sta $0500,x
 inx
 bne r2
r3: lda $0628,x
 sta $0600,x
 inx
 bne r3
r4: lda $0728,x
 sta $0700,x
 inx
 cpx #$c0
 bne r4
 ldx #39
 lda #32
r5: sta $07c0,x
 dex
 bpl r5
 lda #$c0
 sta zlo
 lda #$07
 sta zhi
 jsr fill
 jmp roll
fill: ldy #0
f1: jsr rnd
 and #1
 ora zset
 sta (zlo),y
 jsr wait
 iny
 cpy #40
 bne f1
 rts
rnd: stx zrx
 ldx #8
 lda zsd
rq: asl
 rol zse
 bcc rn
 eor #$2d
rn: dex
 bne rq
 sta zsd
 ldx zrx
 rts
wait: tya         ; four tiles a frame, and a note every twenty
 and #3
 bne wd
 jsr vsync
 inc zbeat
 lda zbeat
 cmp #5
 bne w1
 lda #0
 sta zbeat
 jsr rnd             ; the dice that pick the tiles pick the notes
 and #7
 clc
 adc zlift
 jsr effect
 jsr rnd
 cmp #40
 bcs w1
 lda zlift
 eor #4
 sta zlift
w1:             ; and any key swaps curves for diagonals
 lda #0
 sta $dc00
 lda $dc01
 cmp #$ff
 beq up
 lda zx
 bne wd
 lda #1
 sta zx
 lda zset
 eor #2
 sta zset
wd: rts
up: lda #0
 sta zx
 rts
zbeat = $17
zlift = $18
tiles: '''+by(truchet()+dia)+'''
mazeco: '''+by([[14,14,3,3,13,13,7,7,10,10,4,4][((y*2+x)//5)%12] for y in range(25) for x in range(40)])+VSYNC+player([],PLUCKS))
BODY=glyph('.######. ######## ##.##.## ######## ######## ##.##.## ######## .######.')
HEAD=glyph('.######. ######## #..##..# #..##..# ######## ##....## ######## .######.')
FOOD=glyph('....##.. ...##... .######. ######## ######.# ######.# .######. ..####..')
WALL=glyph('######## #......# #.####.# #.#..#.# #.#..#.# #.####.# #......# ########')
snake=prg('''
zhx=$10
zhy=$11
zdir=$12
zlo=$13
zhi=$14
zhead=$15
ztail=$16
zgrow=$17
zsd=$18
zrx=$24
zse=$19
zn=$1a
zs0=$1b
zs1=$1c
znew=$1d
zx=$1e
zy=$1f
zpace=$20
zt=$21
ztens=$25
zfirst=$26
zmsg=$27
best=$02a8           ; two digits: tens, hundreds. The app keeps them between runs
lox=$c000
hix=$c100
 sei
 lda #$ff
 sta $dc02
 lda #0
 sta $dc03
 sta $d020
 sta $d021
 lda #1
 sta zfirst
 lda $d012
 ora #1
 sta zsd
 lda #$5b
 sta zse
 lda #$33         ; letters and digits come from the built-in font
 sta $01
 ldx #0
f1: lda $d000,x
 sta $2000,x
 lda $d100,x
 sta $2100,x
 inx
 bne f1
 lda #$37
 sta $01
 ldx #31
f2: lda tiles,x
 sta $2300,x
 dex
 bpl f2
 lda #$18
 sta $d018
 jsr ticks
start: lda #tnboats
 jsr song
 ldx #0
s1: lda #1
 sta $d800,x
 sta $d900,x
 sta $da00,x
 sta $db00,x
 lda #32
 sta $0400,x
 sta $0500,x
 sta $0600,x
 sta $0700,x
 inx
 bne s1
 ldx #39
s2: lda #99
 sta $0428,x
 sta $07c0,x
 lda #14
 sta $d828,x
 sta $dbc0,x
 lda lineco,x
 sta $d800,x
 lda line,x
 sta $0400,x
 dex
 bpl s2
 lda #<$0450
 sta zlo
 lda #>$0450
 sta zhi
 ldx #22
s3: ldy #0
 lda #99
 sta (zlo),y
 ldy #39
 sta (zlo),y
 lda #14             ; the fence is blue
 jsr dye
 ldy #0
 lda #14
 jsr dye
 lda zlo
 clc
 adc #40
 sta zlo
 bcc s4
 inc zhi
s4: dex
 bne s3
 lda #0
 sta zs0
 sta zs1
 sta zhead
 sta ztail
 lda #6
 sta zgrow
 lda #10
 sta zhx
 lda #13
 sta zhy
 lda #3
 sta zdir
 sta znew
 lda #9
 sta zpace
 jsr score
 jsr where
 ldx zhead
 lda zlo
 sta lox,x
 lda zhi
 sta hix,x
 ldy #0
 lda #96
 sta (zlo),y
 lda zfirst       ; the first time, wait for a key
 beq go
 lda #0
 sta zfirst
 lda #<hello
 ldy #>hello
 jsr say
 jsr anykey
 ldx #17
h1: lda #32
 sta $05c3,x
 sta $0613,x
 dex
 bpl h1
go: lda #tngrass
 jsr song
 jsr food
turn: lda zpace
 sta zt
t1: jsr keys
 jsr vsync
 dec zt
 bne t1
 ldy #0          ; old head becomes body
 jsr where
 lda zhead           ; green, in bands
 and #2
 beq gr
 lda #8
gr: clc
 adc #5
 jsr dye
 lda #97
 sta (zlo),y
 lda znew
 sta zdir
 beq mup
 cmp #1
 beq mdn
 cmp #2
 beq mlf
 inc zhx
 bne moved
mup: dec zhy
 jmp moved
mdn: inc zhy
 jmp moved
mlf: dec zhx
moved: jsr where
 ldy #0
 lda (zlo),y
 pha
 cmp #98
 beq okay
 cmp #32
 beq okay
 pla
 jmp dead
okay: lda #7
 jsr dye
 lda #96
 sta (zlo),y
 inc zhead
 ldx zhead
 lda zlo
 sta lox,x
 lda zhi
 sta hix,x
 pla
 cmp #98
 bne nofood
 lda #fxeat
 jsr effect
 lda zgrow
 clc
 adc #3
 sta zgrow
 inc zs0
 lda zs0
 cmp #10
 bne sc
 lda #0
 sta zs0
 inc zs1
 lda zs1
 cmp #10          ; a hundred apples: 1000 points
 bne sp
 jsr score
 jmp dead
sp: lda zpace
 cmp #4
 bcc sc
 dec zpace
sc: jsr score
 jsr food
nofood: lda zgrow
 beq shrink
 lda zhead        ; the list of body cells holds 256
 sec
 sbc ztail
 cmp #250
 bcs shrink
 dec zgrow
 jmp turn
shrink: ldx ztail
 lda lox,x
 sta zlo
 lda hix,x
 sta zhi
 ldy #0
 lda #32
 sta (zlo),y
 inc ztail
 jmp turn
dead: lda #fxbump
 jsr effect
 ldy #>gameover
 lda #<gameover
 sta zmsg
 sty zmsg+1
 lda zs1          ; keep the best score
 cmp best+1
 bcc d2
 bne d1
 lda best
 cmp zs0
 bcs d2
d1: lda zs0
 sta best
 lda zs1
 sta best+1
 lda #<newbest
 sta zmsg
 lda #fxbest
 jsr effect
 lda #>newbest
 sta zmsg+1
d2: lda zs1
 cmp #10
 bne d3
 lda #<perfect
 sta zmsg
 lda #>perfect
 sta zmsg+1
d3: jsr score
 lda zmsg
 ldy zmsg+1
 jsr say
 ldx #40
d4: jsr vsync
 dex
 bne d4
 jsr anykey
 jmp start
dye: pha              ; colour A for the cell at zlo, Y
 lda zhi
 pha
 clc
 adc #$d4
 sta zhi
 pla
 sta zn
 pla
 sta (zlo),y
 lda zn
 sta zhi
 rts
say: sta sy+1     ; 18 letters at A/Y, and the line about keys below
 sty sy+2
 ldx #17
sy: lda hello,x
 sta $05c3,x
 lda anyk,x
 sta $0613,x
 dex
 bpl sy
 rts
anykey: inc zse   ; waiting makes the next game different
 bne ak
 inc zsd
ak: jsr vsync
 lda #0
 sta $dc00
 lda $dc01
 cmp #$ff
 beq anykey
 rts
score: ldx #6
 ldy zs0
 lda zs1
 jsr number
 ldx #35
 ldy best
 lda best+1
number: sty ztens  ; hundreds A, tens Y at column X
 ldy #32
 cmp #10
 bcc nu
 lda #0
 ldy #49
nu: clc
 adc #48
 sta $0401,x
 tya
 sta $0400,x
 lda ztens
 clc
 adc #48
 sta $0402,x
 lda #48
 sta $0403,x
 rts
where: ldx zhy      ; zlo/zhi = address of the head
 lda rowl,x
 clc
 adc zhx
 sta zlo
 lda rowh,x
 adc #0
 sta zhi
 rts
food: jsr rnd
 and #31
 clc
 adc #4
 sta zx
 jsr rnd
 and #15
 clc
 adc #5
 tax
 lda rowl,x
 clc
 adc zx
 sta zlo
 lda rowh,x
 adc #0
 sta zhi
 ldy #0
 lda (zlo),y
 cmp #32
 bne food
 lda #10
 jsr dye
 lda #98
 sta (zlo),y
 rts
rnd: stx zrx
 ldx #8
 lda zsd
rq: asl
 rol zse
 bcc rn
 eor #$2d
rn: dex
 bne rq
 sta zsd
 ldx zrx
 rts
keys: lda #$fd      ; W A S and shift
 sta $dc00
 lda $dc01
 sta zn
 lda #$fb          ; D
 sta $dc00
 lda $dc01
 and #4
 beq kr
 lda zn
 and #2
 beq ku
 lda zn
 and #4
 beq kl
 lda zn
 and #$20
 beq kd
 lda #$fe          ; cursor keys
 sta $dc00
 lda $dc01
 sta zy
 and #$80
 beq kv
 lda zy
 and #4
 beq kh
 rts
kv: lda zn
 bmi kd
ku: lda zdir
 cmp #1
 beq kx
 lda #0
 sta znew
kx: rts
kd: lda zdir
 beq kx
 lda #1
 sta znew
 rts
kh: lda zn
 bmi kr
kl: lda zdir
 cmp #3
 beq kx
 lda #2
 sta znew
 rts
kr: lda zdir
 cmp #2
 beq kx
 lda #3
 sta znew
 rts
'''+VSYNC+player(['boats','grass'],['eat','bump','best'])+'''
lineco: '''+by([7]*14+[13]*14+[7]*12)+'''
rowl: '''+by([(0x400+40*i)&255 for i in range(25)])+'''
rowh: '''+by([(0x400+40*i)>>8 for i in range(25)])+'''
line: '''+scr(' SCORE            SNAKE       BEST       '.ljust(40)[:40])+'''
hello: '''+scr('EAT. GROW. REPEAT.')+'''
anyk: '''+scr('  PRESS ANY KEY   ')+'''
gameover: '''+scr('    GAME OVER     ')+'''
newbest: '''+scr('    A NEW BEST    ')+'''
perfect: '''+scr('  A PERFECT 1000  ')+'''
tiles: '''+by(HEAD+BODY+FOOD+WALL))
rain=prg('''
zlo=$10
zhi=$11
zsd=$12
zrx=$16
zse=$13
zc=$14
zr=$15
ypos=$40
len=$70
zcl=$17
 sei
 lda #0
 sta $d020
 sta $d021
 lda $d012
 ora #1
 sta zsd
 lda #$6d
 sta zse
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
 inx
 bne c2
 ldx #39
c3: jsr rnd
 and #31
 sta ypos,x
 jsr rnd
 and #7
 clc
 adc #4
 sta len,x
 dex
 bpl c3
 jsr ticks
loop: lda #39
 sta zc
col: ldx zc
 inc ypos,x
 lda ypos,x
 cmp #25
 jcs tail0
 sta zr
 jsr rnd
 and #31
 cmp #27
 bcc ok
 and #7
 ora #48
ok: jsr put
 lda #1              ; white, then lighter and darker green, then grey
 sta zcl
 ldx zc
 lda ypos,x
 jsr tint
 lda #13
 sta zcl
tail: ldx zc
 lda ypos,x
 cmp #25             ; one that lands sounds
 bne t1
 ldy zc
 lda #15
 sta $d418
 lda drops,y
 jsr effect
t1: sec
 sbc #1
 jsr tint
 lda #5
 sta zcl
 ldx zc
 lda ypos,x
 sec
 sbc #4
 jsr tint
 lda #11
 sta zcl
 ldx zc
 lda ypos,x
 sec
 sbc #8
 jsr tint
 ldx zc
 lda ypos,x
 sec
 sbc len,x
 bmi nx
 cmp #25
 bcs again
 sta zr
 lda #32
 jsr put
 jmp nx
again: lda #$ff
 sta ypos,x
 jsr rnd
 and #15
 clc
 adc #4
 sta len,x
nx: dec zc
 jpl col
 ldx #3
v: jsr vsync
 dex
 bne v
 jmp loop
tail0: lda #13
 sta zcl
 jmp tail
tint: cmp #25
 bcs tr
 tay
 lda rowl,y
 sta zlo
 lda rowh,y
 clc
 adc #$d4
 sta zhi
 ldy zc
 lda zcl
 sta (zlo),y
tr: rts
put: pha
 ldy zr
 lda rowl,y
 sta zlo
 lda rowh,y
 sta zhi
 ldy zc
 pla
 sta (zlo),y
 rts
rnd: stx zrx
 ldx #8
 lda zsd
rq: asl
 rol zse
 bcc rn
 eor #$2d
rn: dex
 bne rq
 sta zsd
 ldx zrx
 rts
'''+VSYNC+player([],PLUCKS)+'''
drops: '''+by([(i*5+i//3)%12 for i in range(40)])+'''
rowl: '''+by([(0x400+40*i)&255 for i in range(25)])+'''
rowh: '''+by([(0x400+40*i)>>8 for i in range(25)]))
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)),'pictures.py')).read())
B=os.path.dirname(os.path.abspath(__file__))
tunebox=source('tunebox',**TUNEBOX)
tune=source('tune',tables=tune_tables(),tints=by(SOUND_TINTS),rowl=by([(0x404+40*i)&255 for i in range(25)]),rowh=by([(0x404+40*i)>>8 for i in range(25)]),
    foot=scr('SPACE STOPS IT, AND LETS IT GO ON'.center(40)),data=by(tune_data('LANTERNS',LANTERNS,[0,0,1,0,2,1])))
for n,b in dict(party=party,lamps=lamps,skates=skates,tune=tune,edges=edges,tunebox=tunebox,rooftops=rooftops,swarm=swarm,raster=raster,snake=snake,maze=maze,plasma=plasma,rain=rain).items():
    open(f'{B}/{n}.prg','wb').write(b); print(n,len(b),'bytes, ends at',hex(0x801+len(b)-2))
