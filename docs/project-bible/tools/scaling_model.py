"""Derived estimates only; no engine measurement."""
import argparse,csv,math

def rows():
    for h in [.0625,.01]:
        for L in [1,4,10,100,192]:
            yield ['dense_volume',f'h={h}m cube={L}m',round((L/h)**3), 'bytes at 1 B/voxel']
        for lod in range(12):
            edge=64*h*2**lod
            yield ['clipmap_reach',f'h={h}m lod={lod} N=31',15*edge,'m']
        for H in [1080,1440,2160]:
            yield ['one_pixel_distance',f'h={h}m H={H} FOVy=60',h*H/(2*math.tan(math.pi/6)),'m']
    for b in [68,128,132,272,512,576]:
        yield ['flat_surface_payload',f'120x120m 8cm bricks {b}B each',2250000*b,'bytes excluding overhead']
    for dx in [.01,.02,.04,.08,.16,.32,.64,1.28]:
        yield ['fluid_cells',f'dx={dx}m',1/dx**3,'cells per m3 (ideal dense)']
        yield ['advective_cfl',f'dx={dx}m C=.5 speed=2m/s',.5*dx/2,'s (simplified)']
if __name__=='__main__':
    p=argparse.ArgumentParser();p.add_argument('--output',default='scaling-model.csv');a=p.parse_args()
    with open(a.output,'w',newline='') as f:
        w=csv.writer(f);w.writerow(['model','assumptions','value','unit']);w.writerows(rows())
