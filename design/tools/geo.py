import json, math
G = json.load(open('/tmp/claude-0/s/902080988843/scratchpad/ne/c50.geojson'))
LON0, LON1, LAT0, LAT1 = -13, 27, -4, 63.5

def merc(lat): return math.degrees(math.log(math.tan(math.pi/4 + math.radians(lat)/2)))
def pt(lon, lat): return (lon, -merc(lat))

def clip_ring(ring):
    def clip(poly, inside, inter):
        out = []
        for i in range(len(poly)):
            a, b = poly[i-1], poly[i]
            ia, ib = inside(a), inside(b)
            if ib:
                if not ia: out.append(inter(a, b))
                out.append(b)
            elif ia: out.append(inter(a, b))
        return out
    def ix(x): return lambda a,b: (x, a[1]+(b[1]-a[1])*(x-a[0])/(b[0]-a[0]))
    def iy(y): return lambda a,b: (a[0]+(b[0]-a[0])*(y-a[1])/(b[1]-a[1]), y)
    p = ring[:-1] if ring[0]==ring[-1] else ring[:]
    for ins, it in [(lambda q:q[0]>=LON0, ix(LON0)), (lambda q:q[0]<=LON1, ix(LON1)), (lambda q:q[1]>=LAT0, iy(LAT0)), (lambda q:q[1]<=LAT1, iy(LAT1))]:
        if not p: return []
        p = clip(p, ins, it)
    return p

def dp(pts, tol):
    if len(pts) < 3: return pts
    def d(p, a, b):
        dx, dy = b[0]-a[0], b[1]-a[1]
        if dx == dy == 0: return math.hypot(p[0]-a[0], p[1]-a[1])
        t = max(0, min(1, ((p[0]-a[0])*dx + (p[1]-a[1])*dy)/(dx*dx+dy*dy)))
        return math.hypot(p[0]-a[0]-t*dx, p[1]-a[1]-t*dy)
    keep = [False]*len(pts); keep[0] = keep[-1] = True; st = [(0, len(pts)-1)]
    while st:
        i, j = st.pop(); m, k = 0, -1
        for n in range(i+1, j):
            dd = d(pts[n], pts[i], pts[j])
            if dd > m: m, k = dd, n
        if m > tol: keep[k] = True; st += [(i, k), (k, j)]
    return [p for p, kf in zip(pts, keep) if kf]

def area(r): return abs(sum(r[i-1][0]*r[i][1]-r[i][0]*r[i-1][1] for i in range(len(r)))/2)

def f(v): return f"{v:.2f}".rstrip("0").rstrip(".")
COUNTRY = {}
for ft in G["features"]:
    g = ft["geometry"]; polys = g["coordinates"] if g["type"] == "MultiPolygon" else [g["coordinates"]]
    d = []
    for poly in polys:
        for ring in poly[:1]:            # outer rings only (lakes ignored)
            c = clip_ring(ring)
            if len(c) < 3 or area(c) < 0.04: continue
            c = dp(c, 0.13)
            if len(c) < 3: continue
            pts = [pt(*p) for p in c]
            d.append("M" + "L".join(f"{f(x)} {f(y)}" for x, y in pts) + "Z")
    if d: COUNTRY[ft["properties"]["name"]] = "".join(d)

# view window (svg units): lon -12..26, mercator y chosen so France sits ~1/3 from top
VX, VW = -12.0, 38.0
VH = VW * 844 / 390
top = merc(46) + 0.34 * VH
VIEWBOX = f"{VX} {-top:.2f} {VW} {VH:.2f}"
def thumb_vb(w=22, ratio=254/270, lat_top=57.5, lon0=-6.0):
    return f"{lon0} {-merc(lat_top):.2f} {w} {w*ratio:.2f}"
def U(lon, lat): return pt(lon, lat)
def poly(pts):
    return "M" + "L".join(f"{f(x)} {f(y)}" for x, y in (pt(a, b) for a, b in pts)) + "Z"
def smooth(pts, closed=True):
    p = [pt(a, b) for a, b in pts]; n = len(p)
    g = (lambda i: p[i % n]) if closed else (lambda i: p[max(0, min(n-1, i))])
    d = f"M{f(p[0][0])} {f(p[0][1])}"
    for i in (range(n) if closed else range(n-1)):
        p0, p1, p2, p3 = g(i-1), g(i), g(i+1), g(i+2)
        c1 = (p1[0]+(p2[0]-p0[0])/6, p1[1]+(p2[1]-p0[1])/6); c2 = (p2[0]-(p3[0]-p1[0])/6, p2[1]-(p3[1]-p1[1])/6)
        d += f"C{f(c1[0])} {f(c1[1])} {f(c2[0])} {f(c2[1])} {f(p2[0])} {f(p2[1])}"
    return d + ("Z" if closed else "")

# Country -> colour slot (0 = player). Others by table, fallback hash.
SLOT = {"France":0,"Spain":2,"Portugal":3,"Italy":1,"Germany":5,"United Kingdom":4,"Ireland":5,"Poland":6,"Belgium":3,"Netherlands":2,"Switzerland":6,"Austria":4,
        "Morocco":4,"Algeria":3,"Tunisia":5,"Libya":6,"Mali":2,"Niger":1,"Mauritania":4,"Chad":5,"Nigeria":3,"Czechia":3,"Slovakia":5,"Hungary":2,"Romania":1,"Ukraine":4,"Belarus":2,"Lithuania":3,"Norway":1,"Sweden":6,"Denmark":4,
        "Greece":2,"Bulgaria":3,"Serbia":5,"Croatia":6,"Bosnia and Herz.":4,"Albania":1,"Slovenia":3,"Moldova":6,"Latvia":5,"Western Sahara":6,"Egypt":1,"Cameroon":4,"Burkina Faso":6,"Benin":2,"Togo":4,"Ghana":5,"Côte d'Ivoire":3,"Guinea":6,"Senegal":1,"Sudan":2}
def slot(name): return SLOT.get(name, (sum(map(ord, name)) % 5) + 1)

FR_SEL = [(3.1,46.2),(3.0,48.0),(5.2,48.6),(6.4,47.2),(5.2,45.9)]
CAP = [(6.2,47.7),(6.0,49),(6.2,51),(6.6,54.2),(8.6,55),(9.6,53),(9.2,51.6),(10.3,50.2),(9.8,48.9),(10.6,47.8)]
FRONT = [(8.6,55),(9.6,53),(9.2,51.6),(10.3,50.2),(9.8,48.9),(10.6,47.8)]
FINGER = [(7.0,47.9),(7.9,49.6),(7.5,51.8),(8.3,53.7)]
FR_PROV = [[(-1.8,46.2),(2,47.3),(6.2,46.8)],[(2,47.3),(2.6,51.2)],[(2,47.3),(3.2,43)],[(-3.5,47.6),(2,47.3)],[(0.5,44.6),(3.2,43.2)],[(4.2,47.4),(6,50)]]
LABELS = [("ИСПАНИЯ",-3.7,40.2),("ФРАНЦИЯ",-0.4,45.6),("ИТАЛИЯ",12.4,43.2),("ГЕРМАНИЯ",12.2,51.0),("БРИТАНИЯ",-2.2,53.6),("МАРОККО",-6.3,32.3),("АЛЖИР",2.6,28.5),("ЛИВИЯ",18.5,27.5),("ПОЛЬША",19.4,52.2),("ТУНИС",9.3,34.2)]
