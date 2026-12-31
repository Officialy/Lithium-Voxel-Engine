"""Small independent discrete reference, not engine implementation."""
import unittest, random
from collections import deque
from fractions import Fraction

def split(v, size=512):
    return divmod(v,size)

def rank64(mask, i):
    if not 0<=i<64: raise ValueError(i)
    lo=mask & 0xffffffff; hi=(mask>>32)&0xffffffff
    if i<32: return (lo & ((1<<i)-1)).bit_count()
    return lo.bit_count()+(hi & ((1<<(i-32))-1)).bit_count()

def encode_leaf(values):
    if len(values)!=512 or any(not 0<=v<=255 for v in values): raise ValueError('invalid leaf')
    pal=sorted(set(values)); n=len(pal)
    if n==1:return ('uniform',bytes(pal),b'')
    bits=1 if n<=2 else 2 if n<=4 else 4 if n<=16 else 8
    if bits==8:return ('raw',b'',bytes(values))
    lookup={v:i for i,v in enumerate(pal)}; payload=bytearray(512*bits//8)
    for i,v in enumerate(values):payload[i*bits//8]|=lookup[v] << (i*bits%8)
    return (str(bits),bytes(pal),bytes(payload))

def decode_leaf(encoded):
    tag,pal,data=encoded
    if tag=='uniform':
        if len(pal)!=1 or data:raise ValueError('uniform')
        return [pal[0]]*512
    if tag=='raw':
        if pal or len(data)!=512:raise ValueError('raw')
        return list(data)
    if tag not in ('1','2','4'):raise ValueError('tag')
    bits=int(tag)
    if not 2<=len(pal)<=2**bits or len(data)!=512*bits//8:raise ValueError('size')
    ids=[(data[i*bits//8]>>(i*bits%8))&((1<<bits)-1) for i in range(512)]
    if max(ids)>=len(pal):raise ValueError('index')
    return [pal[i] for i in ids]

def shared_aperture(side_a,side_b):
    if len(side_a)!=len(side_b):raise ValueError('face mismatch')
    return sum(not a and not b for a,b in zip(side_a,side_b))

def open_components(n, solid):
    remaining={(x,y,z) for x in range(n) for y in range(n) for z in range(n)}-set(solid)
    components=[]
    while remaining:
        start=min(remaining);remaining.remove(start);queue=deque([start]);comp={start}
        while queue:
            p=queue.popleft()
            for axis in range(3):
                for sign in (-1,1):
                    q=list(p);q[axis]+=sign;q=tuple(q)
                    if q in remaining:remaining.remove(q);comp.add(q);queue.append(q)
        components.append(comp)
    return components

def split_amount(q,weights):
    if q<0 or not weights or min(weights)<0 or sum(weights)<=0:raise ValueError('invalid split')
    exact=[Fraction(q*w,sum(weights)) for w in weights];out=[x.numerator//x.denominator for x in exact]
    order=sorted(range(len(weights)),key=lambda i:(-(exact[i]-out[i]),i))
    for i in order[:q-sum(out)]:out[i]+=1
    return out

def plan_displacement(amount,capacities):
    if amount<0 or any(x<0 for x in capacities):raise ValueError('invalid')
    if sum(capacities)<amount:return None
    result=[];remaining=amount
    for cap in capacities:
        q=min(remaining,cap);result.append(q);remaining-=q
    return result

class OracleTests(unittest.TestCase):
    def test_split(self):
        for v in [-13400000000,-513,-512,-1,0,1,511,512,13400000000]:
            r,l=split(v);self.assertEqual(r*512+l,v);self.assertTrue(0<=l<512)
    def test_rank(self):
        rng=random.Random(42)
        for m in [0,2**64-1,1<<32,1<<63]+[rng.getrandbits(64) for _ in range(500)]:
            for i in range(64):self.assertEqual(rank64(m,i),(m&((1<<i)-1)).bit_count())
    def test_codecs(self):
        rng=random.Random(53)
        for n in [1,2,3,4,5,16,17,256]:
            for _ in range(100):
                ids=rng.sample(range(256),n);v=[rng.choice(ids) for _ in range(512)]
                self.assertEqual(decode_leaf(encode_leaf(v)),v)
    def test_corrupt(self):
        with self.assertRaises(ValueError):decode_leaf(('2',b'\0\1',bytes([255])*128))
    def test_aperture(self):
        self.assertEqual(shared_aperture([False,True,False,True],[False,False,True,True]),1)
    def test_wall(self):
        n=16;s={(7,y,z) for y in range(n) for z in range(n)}
        c=open_components(n,s);self.assertEqual(sorted(map(len,c)),[7*256,8*256])
        s.remove((7,8,8));self.assertEqual(len(open_components(n,s)),1)
    def test_corner(self):
        s={(x,y,z) for x in range(2) for y in range(2) for z in range(2)}-{(0,0,0),(1,1,1)}
        self.assertEqual(len(open_components(2,s)),2)
    def test_split_ledger(self):
        r=random.Random(123)
        for _ in range(1000):
            q=r.randrange(10**12);w=[r.randrange(1,100) for _ in range(8)]
            out=split_amount(q,w);self.assertEqual(sum(out),q);self.assertTrue(min(out)>=0)
    def test_displacement(self):
        self.assertIsNone(plan_displacement(100,[20,30]));self.assertEqual(plan_displacement(100,[20,100]),[20,80])
    def test_projection_sign(self):
        # Internal face outward from i, target zero; w*dp=-Qstar.
        qstar=Fraction(3,10);w=Fraction(1,20);dp=-qstar/w
        self.assertEqual(qstar+w*dp,0)
if __name__=='__main__':unittest.main(verbosity=2)
