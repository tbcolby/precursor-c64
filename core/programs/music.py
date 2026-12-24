"""The tunes and effects, all written for this app, and the tables player.s reads.

A pattern is text: a note is c4 or c#4, `.` lets go, `-` holds on, `:n` sets how
many steps each one after it lasts, `iname` picks an instrument. In an order
list a number like +5 or -12 moves the patterns after it, and | is where the
voice begins again.
"""
NOTES={n:i for i,n in enumerate('c c# d d# e f f# g g# a a# b'.split())}
# attack/decay, sustain/release, wave, pulse width, chord, trembles, falls, click
CHORDS=dict(one=[0]*4,minor=[0,3,7,12],major=[0,4,7,12],fifth=[0,7,12,7],oct=[0,12,0,12],sus=[0,5,7,12],six=[0,3,8,12],seven=[0,4,7,10])
INSTR=dict(
 bass=(0x08,0x55,0x20,8,'one',0,0,0), pluck=(0x09,0x00,0x40,4,'one',0,0,0), lead=(0x18,0x88,0x40,6,'one',1,0,0),
 soft=(0x3a,0x79,0x10,8,'one',1,0,0), bell=(0x0b,0x0a,0x10,8,'one',0,0,0), pad=(0xb9,0x9b,0x40,5,'one',1,0,0),
 padlow=(0xa9,0xab,0x20,5,'one',0,0,0),
 minor=(0x09,0x26,0x40,7,'minor',0,0,0), major=(0x09,0x26,0x40,7,'major',0,0,0), sus=(0x09,0x26,0x40,7,'sus',0,0,0),
 six=(0x09,0x26,0x40,7,'six',0,0,0),
 kick=(0x07,0x00,0x10,8,'one',0,1,0x81), snare=(0x07,0x00,0x80,8,'one',0,0,0x81), hat=(0x02,0x00,0x80,8,'one',0,0,0),
 tuba=(0x18,0x44,0x10,8,'one',0,0,0),
)
SONGS={}
def tune(name,title,speed,filt,voices,**pats): SONGS[name]=(title,speed,filt,voices,pats)

# A night train: the bass runs in eighths, the drums share its voice.
tune('train','NIGHT TRAIN',6,('low',10,1,30,1),[
 'b1 b1 b2 b3 | b1 b1 b2 b3 b1 b1 b2 b3 b4 b5 b4 b6',
 'c1 c1 c2 c3 | c1 c1 c2 c3 c1 c1 c2 c3 c4 c5 c4 c6',
 'z z z z | m1 m2 m3 m4 m1 m2 m3 m5 n1 n2 n1 n3'],
 z=':32 .',
 b1='ikick c3:2 ibass a1:1 a1 isnare c5:2 ibass a2:1 g2 ikick c3:2 ibass a1:1 a1 isnare c5:2 ibass e2:1 g2',
 b2='ikick c3:2 ibass f1:1 f1 isnare c5:2 ibass f2:1 e2 ikick c3:2 ibass f1:1 f1 isnare c5:2 ibass c2:1 e2',
 b3='ikick c3:2 ibass g1:1 g1 isnare c5:2 ibass g2:1 f2 ikick c3:2 ibass e1:1 e1 isnare c5:2 ibass g#1:1 b1',
 b4='ikick c3:2 ibass d2:1 d2 isnare c5:2 ibass d3:1 c3 ikick c3:2 ibass d2:1 d2 isnare c5:2 ibass a1:1 c2',
 b5='ikick c3:2 ibass a1:1 a1 isnare c5:2 ibass a2:1 g2 ikick c3:2 ibass a1:1 a1 isnare c5:2 ibass c2:1 b1',
 b6='ikick c3:2 ibass e1:1 e1 isnare c5:2 ibass e2:1 d2 ikick c3:2 ibass e1:1 g#1 isnare c5:1 c5 c5 c5',
 c1=':2 . iminor a3 . a3:1 a3 :2 . a3 . a3', c2=':2 . imajor f3 . f3:1 f3 :2 . f3 . f3',
 c3=':2 . imajor g3 . g3:1 g3 :2 . e3 . e3', c4=':2 . iminor d3 . d3:1 d3 :2 . d3 . d3',
 c5=':2 . iminor a3 . a3:1 a3 :2 . a3 . a3', c6=':2 . imajor e3 . e3:1 e3 :2 . e3 :1 e3 e3 e3 e3',
 m1='ilead :3 e4 :1 d4 :2 c4 d4 :3 e4 :1 g4 :4 e4', m2=':3 a4 :1 g4 :2 e4 c4 :6 d4 :2 .',
 m3=':3 c4 :1 d4 :2 e4 f4 :3 a4 :1 g4 :4 f4', m4=':3 g4 :1 f4 :2 e4 d4 :3 b3 :1 d4 :4 e4', m5=':2 d4 e4 g#4 b4 :6 a4 :2 .',
 n1=':2 a4 f4 d4 f4 :1 a4 b4 :2 a4 :4 f4', n2=':2 c5 a4 e4 a4 :1 c5 b4 :2 a4 :4 e4', n3=':2 b4 g#4 e4 g#4 :1 b4 c5 b4 a4 g#4 f#4 e4 d4')

# Paper boats: a waltz. Three beats of two steps.
tune('boats','PAPER BOATS',7,('low',4,4,70,2),[
 'a b c d a b e f',
 'w1 w2 w3 w4 w1 w2 w5 w1',
 'o1 o2 o3 o4 o1 o2 o5 o1'],
 a='isoft :6 g4 :4 e4 :2 f4 :6 g4 :4 c5 :2 b4', b=':6 a4 :4 f4 :2 g4 :12 a4', c=':6 g4 :4 e4 :2 d4 :6 c4 :4 e4 :2 g4', d=':6 f4 :4 e4 :2 c4 :12 d4',
 e=':4 a4 :2 b4 :4 c5 :2 a4 :4 g4 :2 e4 :4 d4 :2 b3', f=':18 c4 :6 .',
 w1='ituba :6 c2 g1 c2 g1', w2=':6 f1 c2 f1 c2', w3=':6 c2 g1 a1 e1', w4=':6 d2 a1 g1 d2', w5=':6 f1 f1 g1 g1',
 o1='ipluck :2 . e3 g3 . e3 g3 . e3 g3 . e3 g3', o2=':2 . f3 a3 . f3 a3 . f3 a3 . f3 c4',
 o3=':2 . e3 g3 . e3 g3 . e3 a3 . c3 a3', o4=':2 . f3 a3 . f3 a3 . f3 b3 . g3 b3', o5=':2 . f3 a3 . a3 c4 . f3 b3 . g3 b3')

# Low sun: long notes under a filter that opens and closes.
tune('sun','LOW SUN',10,('low',12,3,14,1),[
 'l1 l2 l3 l4',
 'h1 h2 h3 h4 +0 h1 h2 h3 h5',
 'z z s1 s2 s1 s3 z s4'],
 z=':32 .',
 l1='ipadlow :16 d2 a1', l2=':16 a#1 f1', l3=':16 g1 d2', l4=':16 c2 a1',
 h1='ipad :8 d3 f3 a3 f3', h2=':8 d3 f3 a#3 a3', h3=':8 d3 g3 a#3 g3', h4=':8 e3 g3 c#3 e3', h5=':8 e3 c4 a3 c#4',
 s1='ibell :4 a4 :2 f4 g4 :8 a4 :2 c5 a4 g4 f4 :8 g4', s2=':4 a#4 :2 a4 g4 :8 f4 :4 e4 d4 :8 c#4',
 s3=':2 a#4 c5 d5 a#4 :8 a4 :2 g4 e4 c#4 e4 :8 d4', s4=':4 d5 a4 f4 d4 :2 e4 f4 g4 a4 :8 a4')

# Copper wire: quick, bright, and most of it chords broken into single notes.
E=lambda *n:' '.join(f'{a} {b} {c} {b}' for a,b,c in n)
tune('wire','COPPER WIRE',5,('low',6,1,40,1),[
 'a1 a2 a3 a4 a1 a2 a5 a4',
 'k1 k2 k3 k4 k1 k2 k5 k4',
 'z z | t1 t2 t3 t4 t1 t2 t5 t6 z u1 u2 u1 u3'],
 z=':32 .',
 a1='ipluck :1 '+E(('e3','b3','e4'),('g3','b3','e4'),('e3','b3','g4'),('g3','b3','f#4')), a2=':1 '+E(('c3','g3','e4'),('e3','g3','c4'),('c3','g3','g4'),('e3','g3','e4')),
 a3=':1 '+E(('g3','b3','d4'),('b3','d4','g4'),('g3','d4','b4'),('b3','d4','g4')), a4=':1 '+E(('d3','a3','f#4'),('f#3','a3','d4'),('d3','a3','a4'),('f#3','a3','f#4')),
 a5=':1 '+E(('a3','c4','e4'),('c4','e4','a4'),('a3','e4','c5'),('c4','e4','a4')),
 k1='ikick c3:2 ibass :1 e2 e2 ihat c7:2 ibass :2 e1 ikick c3:2 ibass :2 e2 isnare c5:2 ibass :1 b1 d2', k2='ikick c3:2 ibass :1 c2 c2 ihat c7:2 ibass :2 c2 ikick c3:2 ibass :2 c2 isnare c5:2 ibass :1 g1 b1',
 k3='ikick c3:2 ibass :1 g1 g1 ihat c7:2 ibass :2 g1 ikick c3:2 ibass :2 g2 isnare c5:2 ibass :1 d2 g1', k4='ikick c3:2 ibass :1 d2 d2 ihat c7:2 ibass :2 d2 ikick c3:2 ibass :2 d2 isnare c5:2 ibass :1 a1 f#1',
 k5='ikick c3:2 ibass :1 a1 a1 ihat c7:2 ibass :2 a1 ikick c3:2 ibass :2 a2 isnare c5:2 ibass :1 e2 c2',
 t1='ilead :4 b4 :2 g4 :1 f#4 g4 :6 e4 :2 .', t2=':4 c5 :2 b4 :1 a4 b4 :6 g4 :2 .', t3=':2 d5 b4 g4 b4 :6 d5 :2 b4', t4=':3 a4 :1 b4 :2 a4 f#4 :6 d4 :2 .',
 t5=':2 e5 c5 a4 c5 :4 e5 :2 d5 c5', t6=':3 b4 :1 a4 :2 f#4 d#4 :6 e4 :2 .', u1=':1 e5 . b4 . g4 . b4 . e5 . b4 . :4 g4', u2=':1 d5 . a4 . f#4 . a4 . d5 . a4 . :4 f#4', u3=':2 f#4 a4 b4 d#5 :8 e5')

# For Snake: a bass that creeps about under the grass.
tune('grass','GRASS',7,('low',8,2,24,1),[
 'z z z z z z z z','s1 s1 s2 s3','z t1 t2 t1 t3 z t1 t2'],
 z=':32 .',
 s1='ibass :2 e2 . e2 g2 . e2 :1 a2 b2 :2 g2 :2 e2 . e2 g2 . b2 :1 a2 g2 :2 d2',s2=':2 a1 . a1 c2 . a1 :1 d2 e2 :2 c2 a1 . a1 c2 . e2 :1 d2 c2 :2 g1',
 s3=':2 b1 . b1 d2 . b1 :1 e2 f#2 :2 d2 b1 . b1 d2 . f#2 :1 e2 d2 :2 d#2',
 t1='ipluck :2 . :1 e4 g4 :4 b4 :2 . :1 a4 g4 :4 e4 :2 . :1 e4 g4 :4 b4 :2 d5 b4 :4 a4',t2=':2 . :1 c4 e4 :4 a4 :2 . :1 g4 e4 :4 c4 :2 . :1 c4 e4 :4 a4 :2 c5 a4 :4 g4',
 t3=':2 . :1 d4 f#4 :4 b4 :2 . :1 a4 f#4 :4 d4 :2 . :1 d4 f#4 :4 b4 :2 d#5 b4 :4 f#4')

# For Rooftops: only voices 2 and 3, so that the effects have the first.
tune('roofs','ROOFTOPS',6,('low',6,2,28,1),[
 'z z z z z z z z',
 'r1 r1 r2 r3 r1 r1 r2 r4',
 'q1 q1 q2 q3 q1 q1 q2 q4 y1 y1 y2 y3 y1 y1 y2 y4'],
 z=':32 .',
 r1='ibass :2 d2 d3 a2 d3 :1 d2 d2 :2 c3 a2 c3', r2=':2 a#1 a#2 f2 a#2 :1 a#1 a#1 :2 a2 f2 a2', r3=':2 c2 c3 g2 c3 :1 c2 c2 :2 e2 g2 a#2', r4=':2 a1 a2 e2 a2 :1 a1 a1 :2 c#2 e2 g2',
 q1='iminor :2 . d3 . :1 d3 d3 :2 . d3 . d3', q2='imajor :2 . a#2 . :1 a#2 a#2 :2 . a#2 . a#2', q3=':2 . c3 . :1 c3 c3 :2 . c3 . c3', q4=':2 . a2 . :1 a2 a2 :2 . a2 . a2',
 y1='ipluck :2 a3 :1 f3 d3 :2 f3 a3 :4 d4 a3', y2=':2 a#3 :1 f3 d3 :2 f3 a#3 :4 d4 a#3', y3=':2 c4 :1 g3 e3 :2 g3 c4 :4 e4 c4', y4=':2 c#4 :1 a3 e3 :2 a3 c#4 :2 e4 g4 e4 c#4')

# For Plasma: chords that melt into each other.
tune('glass','SLOW GLASS',12,('low',14,7,12,1),[
 'v1 v2 v3 v4','x1 x2 x3 x4','g1 g2 g3 g4 g1 g5 g3 g6'],
 v1='ipadlow :16 a1 e2',v2=':16 f1 c2',v3=':16 d2 a1',v4=':16 e2 b1',
 x1='ipad :16 c4 b3',x2=':16 a3 g3',x3=':16 f3 a3',x4=':16 g#3 b3',
 g1='ibell :4 e4 a4 c5 b4 :8 e4 g4',g2=':4 c5 a4 f4 a4 :16 e4',g3=':4 a4 f4 d4 f4 :8 a4 c5',g4=':4 b4 g#4 e4 g#4 :16 b4',g5=':4 a4 c5 e5 c5 :16 g4',g6=':4 d5 b4 g#4 b4 :16 e4')

# For the party: four on the floor.
tune('party','LIGHTS ON',6,('low',9,2,40,1),[
 'b1 b2 b3 b4','c1 c2 c3 c4 c1 c2 c3 c5','z z z z m1 m2 m3 m4 m1 m2 m5 m6 n1 n2 n3 n4'],
 z=':16 .',
 b1='ikick :1 c3 ibass a1 a2 a1 isnare c5 ibass a1 a2 a1 ikick c3 ibass a1 a2 a1 isnare c5 ibass a1 g1 a1',
 b2='ikick :1 c3 ibass f1 f2 f1 isnare c5 ibass f1 f2 f1 ikick c3 ibass f1 f2 f1 isnare c5 ibass f1 e1 f1',
 b3='ikick :1 c3 ibass c2 c3 c2 isnare c5 ibass c2 c3 c2 ikick c3 ibass c2 c3 c2 isnare c5 ibass c2 b1 c2',
 b4='ikick :1 c3 ibass g1 g2 g1 isnare c5 ibass g1 g2 g1 ikick c3 ibass g1 g2 g1 isnare c5 isnare c5 c5 c5',
 c1='iminor :2 . a3 . a3 . a3 :1 . a3 :2 a3',c2='imajor :2 . f3 . f3 . f3 :1 . f3 :2 f3',c3='imajor :2 . c4 . c4 . c4 :1 . c4 :2 c4',
 c4='imajor :2 . g3 . g3 . g3 :1 . g3 :2 g3',c5='imajor :2 . g3 . g3 :1 g3 g3 g3 g3 g3 g3 g3 g3',
 m1='ilead :3 e4 a4 :2 b4 :3 c5 b4 :2 a4',m2=':3 a4 g4 :2 f4 :6 a4 :2 .',m3=':3 g4 e4 :2 g4 :3 c5 d5 :2 e5',m4=':3 d5 b4 :2 g4 :6 b4 :2 .',
 m5=':3 e5 d5 :2 c5 :3 g4 c5 :2 e5',m6=':3 d5 c5 :2 b4 :6 g4 :2 .',
 n1='ipluck :1 a4 c5 e5 a5 e5 c5 a4 c5 e5 a5 e5 c5 a4 e4 a4 c5',n2=':1 a4 c5 f5 a5 f5 c5 a4 c5 f5 a5 f5 c5 a4 f4 a4 c5',
 n3=':1 g4 c5 e5 g5 e5 c5 g4 c5 e5 g5 e5 c5 g4 e4 g4 c5',n4=':1 g4 b4 d5 g5 d5 b4 g4 b4 d5 g5 d5 b4 :4 g4')

G=1
def slide(w,a,b,n): return [(w|G,round(256*(a+(b-a)*i/max(1,n-1)))) for i in range(n)]
def seq(w,notes,each): return [(w|G,FQ[note(n)]) for n in notes.split() for _ in range(each)]
def note(t): return NOTES[t[:-1]]+12*int(t[-1])
# On PAL, 985248 cycles a second: c0 is 16.35 Hz.
FQ=[min(65535,round(440*2**((n-57)/12)*16777216/985248)) for n in range(96)]
# voice, attack/decay, sustain/release, pulse width, frames
FX=dict(
 jump=(0,0x02,0xa6,4,slide(0x40,10,34,9)), jump2=(0,0x02,0xa6,2,slide(0x40,20,52,8)), land=(0,0x03,0x00,8,slide(0x10,9,4,4)),
 coin=(0,0x02,0xa7,8,seq(0x40,'e5 b5 e6',3)), crash=(0,0x0a,0x0a,8,[(0x81,40*256),(0x81,30*256)]+slide(0x80,24,3,26)),
 night=(0,0x03,0xa8,8,seq(0x40,'d4 f4 a4 d5 a4 d5',4)),
 march1=(0,0x07,0x00,8,slide(0x20,10,9,5)), march2=(0,0x07,0x00,8,slide(0x20,9,8,5)), march3=(0,0x07,0x00,8,slide(0x20,8,7,5)), march4=(0,0x07,0x00,8,slide(0x20,7,6,5)),
 shot=(1,0x03,0x85,4,slide(0x40,60,16,12)), burst=(2,0x09,0x00,8,slide(0x80,50,8,14)), dive=(1,0x23,0xa8,3,slide(0x40,48,12,40)),
 lost=(2,0x0c,0x0b,8,slide(0x80,36,2,48)), wave=(1,0x03,0xa8,8,seq(0x40,'c4 e4 g4 c5 e5 g5',4)), catch=(2,0x03,0xa8,4,seq(0x40,'g5 e5 g5 c6',3)),
 eat=(0,0x02,0xa6,6,seq(0x40,'c5 g5 c6',3)), turn=(1,0x02,0x00,8,slide(0x10,12,11,2)), step=(2,0x02,0x00,8,slide(0x10,5,4,2)), bump=(0,0x0b,0x00,8,slide(0x20,14,2,30)),
 tick=(2,0x02,0x00,8,slide(0x10,5,4,2)), slide=(0,0x23,0x05,8,slide(0x80,60,34,14)),
 best=(1,0x03,0xa9,8,seq(0x40,'g4 c5 e5 g5 e5 g5 c6',6)),
)
# Plucked notes that never clash, for the programs that throw dice: the three voices in turn.
for i,n in enumerate('a3 c4 d4 e4 g4 a4 c5 d5 e5 g5 a5 c6'.split()): FX[f'p{i}']=(i%3,0x0b,0x0a,8,seq(0x10,n,5))
PLUCKS=[f'p{i}' for i in range(12)]
def player(songs=(),fx=()):
    """The assembler text of the player with these tunes and effects."""
    ins=['bass']; pats=[]; out={}; txt=[]
    def inst(n):
        if n not in ins: ins.append(n)
        return ins.index(n)
    def pattern(t):
        o=[]
        for k in t.split():
            tail=None
            if k[0]==':': o.append(0x80+int(k[1:])-1); continue
            if k[0]=='i' : o.append(0xa0+inst(k[1:])); continue
            if ':' in k: k,tail=k.split(':'); o.append(0x80+int(tail)-1)
            o.append(0x60 if k=='.' else 0x61 if k=='-' else note(k))
        return o+[255]
    rows=[]
    def steps(b):
        d=1;s=0
        for x in b:
            if 0x80<=x<0xa0: d=x-0x7f
            elif x<0x62: s+=d
        return s
    for n in songs:
        title,speed,(kind,res,route,base,dep),voices,ps=SONGS[n]; name={}; lens={}
        for k,t in ps.items():
            name[k]=len(pats); pats.append(pattern(t)); lens[k]=steps(pats[-1])
        ol=[]; total=[]
        for v,o in enumerate(voices):
            b=[]; loop=0; cnt=0
            for k in o.split():
                if k=='|': loop=len(b)
                elif k[0] in '+-': b.append(0xd0+int(k))
                else: b.append(name[k]); cnt+=lens[k]
            total.append(cnt); lab=f'or_{n}_{v}'; ol.append(lab); txt.append(f'{lab}: '+by(b+[255,loop]))
        assert all(x%16==0 or x%12==0 for x in lens.values()),(n,lens)
        MODE=dict(low=0x10,band=0x20,high=0x40)
        rows.append(f' .byte {speed},{MODE[kind]+15},{res*16+route},{base},{dep},<{ol[0]},<{ol[1]},<{ol[2]},>{ol[0]},>{ol[1]},>{ol[2]},0,0,0,0,0')
        print(' ',n,'steps in each voice',total)
    al=list(CHORDS); t='songs:\n'+'\n'.join(rows or [' .byte 0'])+'\n'+'\n'.join(txt)
    t+='\npatl: '+by([0]) if not pats else '\npatl: '+'\n'.join(f' .byte <pt_{i}' for i in range(len(pats)))+'\npath: '+'\n'.join(f' .byte >pt_{i}' for i in range(len(pats)))
    if not pats: t+='\npath: .byte 0'
    t+='\n'+'\n'.join(f'pt_{i}: '+by(p) for i,p in enumerate(pats))
    t+='\ninstr: '+by(sum(([a,b,c,d,al.index(e)*4,f,g,h] for a,b,c,d,e,f,g,h in (INSTR[i] for i in ins)),[]))
    t+='\nchords: '+by(sum(CHORDS.values(),[]))
    t+='\nfql: '+by([f&255 for f in FQ])+'\nfqh: '+by([f>>8 for f in FQ])
    f=[FX[n] for n in fx] or [(0,0,0,0,[(0,0)])]
    for lab,g in dict(fxvoice=lambda e:e[0],fxad=lambda e:e[1],fxsr=lambda e:e[2],fxpw=lambda e:e[3],fxlen=lambda e:len(e[4])+1).items(): t+=f'\n{lab}: '+by([g(e) for e in f])
    t+='\nfxlo: .byte '+','.join(f'<fx_{i}' for i in range(len(f)))+'\nfxhi: .byte '+','.join(f'>fx_{i}' for i in range(len(f)))
    for i,e in enumerate(f): t+=f'\nfx_{i}: '+by(sum(([w,p&255,p>>8] for w,p in e[4]),[])+[e[4][-1][0]&0xfe,e[4][-1][1]&255,e[4][-1][1]>>8])
    d=os.path.dirname(os.path.abspath(__file__))
    return open(os.path.join(d,'player.s')).read()+t+'\n'+'\n'.join(f'fx{n} = {i}' for i,n in enumerate(fx))+'\n'+'\n'.join(f'tn{n} = {i}' for i,n in enumerate(songs))+'\n'

# ---- the tune screen: 12 sounds, and a tune to begin with ----
SOUNDS='lead soft bell pluck pad bass tuba major minor kick snare hat'.split()
SOUND_TINTS=[7,13,3,14,4,8,9,10,2,15,1,12]
def cells(t):
    """32 steps from the text of a pattern: notes and sounds."""
    n=[];s=[];d=1;i=0
    for k in t.split():
        if k[0]==':': d=int(k[1:]); continue
        if k[0]=='i': i=SOUNDS.index(k[1:]); continue
        if ':' in k: k,x=k.split(':'); d=int(x)
        n+=[255 if k=='.' else note(k)+1]+[0]*(d-1); s+=[i]+[0]*(d-1)
    assert len(n)==32,(t,len(n)); return n,s
def drums(*b): return ' '.join(f'ikick c3:2 ibass {a}:1 {a} isnare c5:2 ibass {a}:1 {c}' for a,c in b)
LANTERNS=[
 ['ilead :2 e4 g4 :4 a4 :2 g4 e4 :4 d4 :2 c4 d4 :4 e4 :2 g4 e4 :3 d4 :1 .',
  ':2 . imajor c4 . c4 . c4 . c4 . iminor a3 . a3 . imajor f3 . g3', drums(('c2','g1'),('c2','e2'),('a1','e2'),('f1','g1'))],
 ['ilead :2 a4 c5 :4 b4 :2 a4 g4 :4 e4 :2 f4 a4 :4 g4 :2 e4 d4 :3 c4 :1 .',
  ':2 . imajor f3 . f3 . c4 . c4 . f3 . g3 . c4 . c4', drums(('f1','c2'),('c2','g1'),('f1','g1'),('c2','g1'))],
 ['ibell :4 e5 c5 g4 e5 d5 b4 :8 g4','ipad :16 c3 g2 '.replace('g2','g3'),
  'ihat c7:2 c7 isnare c5 ihat c7 c7 c7 isnare c5 ihat c7 c7 c7 isnare c5 ihat c7 c7 c7 isnare c5:1 c5 c5 c5'],
]
def tune_data(name,parts,order,speed=6,filt=('low',6,2,40,1),loop=0):
    kind,res,route,base,dep=filt
    d=order+[0]*(64-len(order))+[ord(c) for c in 'TUNE1']+[0]*3+[speed,dict(low=0x10,band=0x20,high=0x40)[kind]+15,res*16+route,base,dep,loop,len(order),len(parts)]+[0]*16
    t=name.center(24); d+=[ord(c)-64 if c.isalpha() else ord(c) for c in t]; d+=[0]*(256-len(d))
    for p in parts:
        c=[cells(v) for v in p]; d+=sum((n for n,_ in c),[])+sum((s for _,s in c),[])+[0]*64
    return d
def tune_tables():
    al=list(CHORDS)
    return ('instr: '+by(sum(([a,b,c,d,al.index(e)*4,f,g,h] for a,b,c,d,e,f,g,h in (INSTR[i] for i in SOUNDS)),[]))
        +'\nchords: '+by(sum(CHORDS.values(),[]))+'\nfql: '+by([f&255 for f in FQ])+'\nfqh: '+by([f>>8 for f in FQ]))
