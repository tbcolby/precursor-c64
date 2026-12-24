"""Levels for SKATES, searched for and solved here: python3 skates.py writes levels.txt.
# rock, * star, , snow, @ start. A level is as hard as its shortest way is long."""
import random,sys
W,H=18,11
D=[(0,-1),(0,1),(-1,0),(1,0)]
def slide(g,p,d):
    """Where a slide ends, and what it passes."""
    x,y=p; seen=[]
    while g[y+d[1]][x+d[0]]!='#':
        x+=d[0]; y+=d[1]; seen.append((x,y))
        if g[y][x]==',': break
    return (x,y),seen
def solve(g,start,stars,most=400000):
    """The shortest way: which arrows, or None."""
    ix={s:1<<i for i,s in enumerate(stars)}; full=(1<<len(stars))-1
    memo={}
    def go(p,k):
        if (p,k) not in memo:
            q,seen=slide(g,p,D[k]); memo[p,k]=(q,sum(ix.get(s,0) for s in seen))
        return memo[p,k]
    seen={(start,0):None}; now=[(start,0)]
    while now:
        nxt=[]
        for s in now:
            for k in range(4):
                q,m=go(s[0],k)
                if q==s[0]: continue
                t=(q,s[1]|m)
                if t in seen: continue
                seen[t]=(s,k)
                if t[1]==full:
                    way=[]
                    while seen[t]: t,k=seen[t]; way.append(k)
                    return way[::-1]
                nxt.append(t)
        if len(seen)>most: return None
        now=nxt
    return None
def make(r,rocks,snow,stars,w,h):
    ox,oy=(W-w)//2,(H-h)//2
    g=[['#']*W for _ in range(H)]
    for y in range(oy+1,oy+h-1):
        for x in range(ox+1,ox+w-1): g[y][x]=' '
    free=[(x,y) for y in range(oy+1,oy+h-1) for x in range(ox+1,ox+w-1)]; r.shuffle(free)
    for _ in range(rocks): x,y=free.pop(); g[y][x]='#'
    for _ in range(snow): x,y=free.pop(); g[y][x]=','
    start=free.pop()
    # Only places that are passed at all.
    reach={start}; now=[start]; passed=set()
    while now:
        p=now.pop()
        for d in D:
            q,seen=slide(g,p,d); passed|=set(seen)
            if q not in reach: reach.add(q); now.append(q)
    good=[p for p in passed if p!=start and g[p[1]][p[0]]==' ']; good.sort(); r.shuffle(good)
    if len(good)<stars+12 or len(reach)<8: return None
    st=[]
    for p in good:
        if all(abs(p[0]-q[0])+abs(p[1]-q[1])>3 for q in st): st.append(p)
        if len(st)==stars: return g,start,st
    return None
if __name__=='__main__':
    r=random.Random(64); out=[]
    #      moves,  size,    rocks, snow, stars
    plan=[(3,8,7,3,0,1),(4,9,7,4,0,2),(5,10,8,5,0,2),(6,11,8,6,0,3),(7,12,9,8,0,3),(8,12,9,8,1,3),(8,13,9,9,2,3),(9,13,10,10,1,3),(9,14,10,11,2,4),(10,14,10,11,2,4),
          (10,15,11,13,2,4),(11,15,11,13,3,4),(11,16,11,14,2,4),(12,16,11,14,3,4),(12,17,11,15,3,4),(13,17,11,16,3,5),(13,18,11,17,2,5),(14,18,11,18,3,5),(14,18,11,18,4,5),(15,18,11,19,3,5),
          (15,18,11,19,4,5),(16,18,11,20,3,6),(16,18,11,20,4,6),(17,18,11,21,3,6),(17,18,11,21,4,6),(18,18,11,22,3,6),(19,18,11,22,4,6),(20,18,11,22,3,6),(21,18,11,23,3,6),(22,18,11,23,3,7)]
    for n,(want,w,h,rocks,snow,stars) in enumerate(plan):
        for t in range(200000):
            m=make(r,rocks,snow,stars,w,h)
            if not m: continue
            way=solve(*m)
            if way and want<=len(way)<=want+1:
                g,s,st=m
                for x,y in st: g[y][x]='*'
                g[s[1]][s[0]]='@'
                out.append(f'{n+1} {len(way)} '+''.join('UDLR'[k] for k in way)+'\n'+'\n'.join(''.join(l) for l in g)); break
        else: sys.exit(f'no level {n+1}')
        print(n+1,t,len(way),flush=True)
    open('levels.txt','w').write('\n\n'.join(out)+'\n')
