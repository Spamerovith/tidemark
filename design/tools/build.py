import sys, os, json
sys.path.insert(0, os.path.dirname(__file__))
from mapdata import *

OUT = "/tmp/claude-0/s/902080988843/scratchpad/root/project"

ICON = {
 "play":'<path d="M7 5l12 7-12 7z"/>',
 "edit":'<path d="M4 20h4L19 9l-4-4L4 16z"/><path d="M13.5 6.5l4 4"/>',
 "layers":'<path d="M12 3l9 5-9 5-9-5z"/><path d="M3 13l9 5 9-5"/>',
 "sliders":'<path d="M4 7h10M18 7h2M4 17h2M10 17h10"/><circle cx="16" cy="7" r="2"/><circle cx="8" cy="17" r="2"/>',
 "pause":'<path d="M8 5v14M16 5v14"/>',
 "cursor":'<path d="M5 3l14 7-6 2-2 6z"/>',
 "wave":'<path d="M3 17c4 0 4-10 9-10s4 10 9 10"/>',
 "menu":'<path d="M4 7h16M4 12h16M4 17h10"/>',
 "undo":'<path d="M9 14L4 9l5-5"/><path d="M4 9h10a6 6 0 010 12h-3"/>',
 "flag":'<path d="M5 21V4"/><path d="M5 4h12l-2 4 2 4H5"/>',
 "chev":'<path d="M9 6l6 6-6 6"/>',
 "chevl":'<path d="M15 6l-6 6 6 6"/>',
 "map":'<path d="M9 4L3 6v14l6-2 6 2 6-2V4l-6 2z"/><path d="M9 4v14M15 6v14"/>',
 "x":'<path d="M6 6l12 12M18 6L6 18"/>',
 "grid":'<rect x="4" y="4" width="7" height="7" rx="1.5"/><rect x="13" y="4" width="7" height="7" rx="1.5"/><rect x="4" y="13" width="7" height="7" rx="1.5"/><rect x="13" y="13" width="7" height="7" rx="1.5"/>',
 "lasso":'<path d="M12 4c5 0 9 2.2 9 5s-4 5-9 5-9-2.2-9-5 4-5 9-5z"/><path d="M8 14c-1 2 0 4 2 5"/>',
}
def ic(name, size=24, color="currentColor", sw=1.8, extra=""):
    return f'<svg width="{size}" height="{size}" viewBox="0 0 24 24" fill="none" stroke="{color}" stroke-width="{sw}" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" {extra}>{ICON[name]}</svg>'

def logo(size, a, b):
    return (f'<svg width="{size}" height="{size}" viewBox="0 0 40 40" aria-hidden="true"><circle cx="20" cy="20" r="17" fill="none" stroke="{b}" stroke-width="2"/>'
            f'<path d="M5 24c5-9 9 5 14-3s9-6 16-8" fill="none" stroke="{a}" stroke-width="3.2" stroke-linecap="round"/></svg>')

import geo
from geo import U
def label_svg(color, op, size=1.0):
    out = []
    for t, lon, lat in geo.LABELS:
        x, y = U(lon, lat)
        out.append(f'<text x="{x:.2f}" y="{y:.2f}" text-anchor="middle" font-size="{size}" font-weight="700" letter-spacing="0.1" fill="{color}" fill-opacity="{op}">{t}</text>')
    return "".join(out)

def map_svg(pfx, V, show_labels=True, show_front=True, extra_defs="", under="", over="", style="position:absolute;inset:0;width:100%;height:100%", vb=None):
    a = V["accent"]; C = geo.COUNTRY
    fills = "".join(f'<path d="{d}" fill="{V["pal"][geo.slot(n)]}"/>' for n, d in C.items())
    allp = "".join(f'<path d="{d}"/>' for d in C.values())
    fr = C["France"]; de = C["Germany"]
    frp = "".join(f'<path d="{geo.smooth(l, closed=False)}"/>' for l in geo.FR_PROV)
    front_d = geo.smooth(geo.FRONT, closed=False); finger_d = geo.smooth(geo.FINGER, closed=False)
    fx, fy = U(*geo.FINGER[-1])
    cap = ""
    if show_front:
        cap = (f'<g clip-path="url(#{pfx}de)"><path d="{geo.smooth(geo.CAP)}" fill="{V["pal"][0]}" fill-opacity="0.95"/></g>'
               f'<path d="{front_d}" fill="none" stroke="{a}" stroke-width="3" stroke-opacity="0.6" filter="url(#{pfx}bl)"/>'
               f'<path d="{front_d}" fill="none" stroke="{a}" stroke-width="2" stroke-linecap="round"/>'
               f'<path d="{finger_d}" fill="none" stroke="#fff" stroke-opacity="0.9" stroke-width="1.6" stroke-dasharray="1 5" stroke-linecap="round"/>'
               f'<circle cx="{fx:.2f}" cy="{fy:.2f}" r="1.5" fill="{a}" fill-opacity="0.22" stroke="{a}" stroke-width="1" class="pulse"/><circle cx="{fx:.2f}" cy="{fy:.2f}" r="0.3" fill="#fff"/>')
    sel_d = geo.poly(geo.FR_SEL)
    sx, sy = U(4.3, 47.2)
    sel = (f'<path d="{sel_d}" fill="#fff" fill-opacity="0.18"/>'
           f'<path d="{sel_d}" fill="none" stroke="{a}" stroke-width="5" stroke-opacity="0.6" stroke-linejoin="round" filter="url(#{pfx}bl)"/>'
           f'<path d="{sel_d}" fill="none" stroke="{a}" stroke-width="1.8" stroke-linejoin="round"/><circle cx="{sx:.2f}" cy="{sy:.2f}" r="0.28" fill="#fff"/>')
    lbl = label_svg(V["label"], V["labelop"]) if show_labels else ""
    viewbox = vb or geo.VIEWBOX
    return (f'<svg class="map" style="{style}" viewBox="{viewbox}" preserveAspectRatio="xMidYMid slice" role="img" aria-label="Карта: Западная Европа и Северная Африка">'
            f'<defs><clipPath id="{pfx}fr"><path d="{fr}"/></clipPath><clipPath id="{pfx}de"><path d="{de}"/></clipPath><filter id="{pfx}bl" x="-30%" y="-30%" width="160%" height="160%"><feGaussianBlur stdDeviation="2.2"/></filter></defs>'
            f'<rect x="-60" y="-140" width="140" height="180" fill="{V["ocean"]}"/>{under}'
            f'<g fill="none" stroke="{V["coast"]}" stroke-width="4" stroke-opacity="0.5" stroke-linejoin="round" filter="url(#{pfx}bl)">{allp}</g>'
            f'<g fill-opacity="{V["palop"]}">{fills}</g>'
            f'<g fill="none" stroke="{V["border"]}" stroke-width="0.8" stroke-linejoin="round">{allp}</g>'
            f'<g clip-path="url(#{pfx}fr)"><g fill="none" stroke="{V["border"]}" stroke-width="0.7" stroke-dasharray="3 3">{frp}</g></g>'
            f'<path d="{fr}" fill="none" stroke="#fff" stroke-opacity="0.4" stroke-width="1" stroke-linejoin="round"/>'
            f'<g clip-path="url(#{pfx}fr)">{sel}</g>{cap}{lbl}{over}</svg>')

def graticule(color, op):
    import math
    lines = []
    for lon in range(-20, 41, 10): lines.append(f'<path d="M{lon} -140V40"/>')
    for lat in range(-10, 71, 10):
        y = -geo.merc(lat); lines.append(f'<path d="M-60 {y:.2f}H80"/>')
    return f'<g fill="none" stroke="{color}" stroke-opacity="{op}" stroke-width="1">{"".join(lines)}</g>'

HEAD = lambda title, font: f'''<!doctype html>
<html lang="ru">
<head>
<meta charset="utf-8">
<title>{title}</title>
<script src="./support.js"></script>
</head>
<body>
<x-dc>
<helmet>
<link rel="preconnect" href="https://fonts.googleapis.com"><link href="https://fonts.googleapis.com/css2?family={font}:wght@400;500;600;700;800&display=swap" rel="stylesheet">
<style>
body{{margin:0}}
@keyframes pulse{{0%,100%{{opacity:1}}50%{{opacity:.45}}}}
.pulse{{animation:pulse 1.8s ease-in-out infinite}}
.map path,.map circle{{vector-effect:non-scaling-stroke}}
</style>
</helmet>
'''
FOOT = '''
</x-dc>
<script type="text/x-dc" data-dc-script data-props='{"$preview":{"width":390,"height":844}}'>
class Component extends DCLogic {
renderVals() { return {}; }
}
</script>
</body>
</html>
'''

def root(V, inner, bg=None):
    return (f'<div style="position:relative;width:390px;height:844px;overflow:hidden;background:{bg or V["ocean"]};'
            f'font-family:\'{V["fontname"]}\',system-ui,sans-serif;color:{V["text"]};-webkit-font-smoothing:antialiased">{inner}</div>')

# ===================== A: Midnight Atlas =====================
A = dict(fontname="Manrope", font="Manrope", ocean="#0A101C", land="#18233A", border="rgba(190,210,235,.30)", coast="rgba(120,170,220,.38)",
         pal=["#4C86B8","#7D74A3","#52897D","#9C7E64","#8A8761","#6E7F98","#5D687B"], palop=0.55, accent="#3DE0C5",
         label="#DCE7F5", labelop=0.62, text="#E8EEF7", muted="#8C9AB0")
glassA = "background:rgba(13,21,37,.64);backdrop-filter:blur(20px);-webkit-backdrop-filter:blur(20px);border:1px solid rgba(255,255,255,.09);box-shadow:0 10px 30px rgba(0,0,0,.35)"

def a_main():
    V = A
    m = map_svg("a1", V, show_labels=True, show_front=False, style="position:absolute;inset:0;width:100%;height:100%;filter:saturate(.8) brightness(.78)")
    inner = (m +
     f'<div style="position:absolute;inset:0;background:linear-gradient(180deg,rgba(10,16,28,.72) 0%,rgba(10,16,28,0) 26%,rgba(10,16,28,0) 44%,rgba(10,16,28,.94) 78%)"></div>'
     f'<div style="position:absolute;left:20px;right:20px;top:58px;display:flex;align-items:center;justify-content:space-between">'
     f'<div style="display:flex;align-items:center;gap:12px">{logo(40,V["accent"],"rgba(255,255,255,.55)")}<div style="font-size:24px;font-weight:800;letter-spacing:-.4px">Tidemark</div></div>'
     f'<button aria-label="Настройки" style="{glassA};width:48px;height:48px;border-radius:24px;display:flex;align-items:center;justify-content:center;color:{V["text"]};padding:0;cursor:pointer">{ic("sliders",22)}</button></div>'
     f'<div style="position:absolute;left:16px;right:16px;bottom:30px;{glassA};border-radius:30px;padding:14px;display:flex;flex-direction:column;gap:12px">'
     f'<button style="height:66px;border-radius:22px;border:0;background:{V["accent"]};color:#04221D;font:800 19px \'Manrope\',sans-serif;display:flex;align-items:center;justify-content:center;gap:10px;cursor:pointer;box-shadow:0 8px 28px rgba(61,224,197,.32)">{ic("play",24,"#04221D",2.2)}Играть</button>'
     f'<div style="display:flex;gap:12px">'
     f'<button style="flex:1;height:58px;border-radius:19px;border:1px solid rgba(255,255,255,.1);background:rgba(255,255,255,.06);color:{V["text"]};font:700 15px \'Manrope\',sans-serif;display:flex;align-items:center;justify-content:center;gap:9px;cursor:pointer">{ic("edit",20)}Редактор</button>'
     f'<button style="flex:1;height:58px;border-radius:19px;border:1px solid rgba(255,255,255,.1);background:rgba(255,255,255,.06);color:{V["text"]};font:700 15px \'Manrope\',sans-serif;display:flex;align-items:center;justify-content:center;gap:9px;cursor:pointer">{ic("flag",20)}Сценарии</button></div>'
     f'<div style="text-align:center;font-size:12px;font-weight:600;color:{V["muted"]};padding-top:2px">Продолжить: Европа, 1936 · Франция</div></div>')
    return HEAD("A1 · Главный экран · Midnight Atlas", A["font"]) + root(V, inner) + FOOT

def a_map():
    V = A
    m = map_svg("a2", V, show_labels=True, show_front=True)
    chip = lambda t: f'<div style="font-size:12px;font-weight:700;color:{V["muted"]}">{t}</div>'
    dockbtn = lambda icn, lbl, active=False: (
        f'<button aria-label="{lbl}" style="width:66px;height:64px;border-radius:22px;border:0;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:4px;'
        f'background:{V["accent"] if active else "transparent"};color:{"#04221D" if active else V["text"]};font:700 11px \'Manrope\',sans-serif;padding:0;cursor:pointer">{ic(icn,24,"currentColor",2)}{lbl}</button>')
    inner = (m +
     f'<div style="position:absolute;inset:0;background:linear-gradient(180deg,rgba(10,16,28,.6) 0%,rgba(10,16,28,0) 18%,rgba(10,16,28,0) 66%,rgba(10,16,28,.7) 100%)"></div>'
     f'<div style="position:absolute;left:16px;right:16px;top:56px;display:flex;align-items:center;justify-content:space-between">'
     f'<div style="{glassA};height:52px;border-radius:26px;padding:0 20px 0 8px;display:flex;align-items:center;gap:12px"><div style="width:36px;height:36px;border-radius:18px;background:{V["pal"][0]};border:2px solid rgba(255,255,255,.7)"></div>'
     f'<div><div style="font-size:16px;font-weight:800;line-height:1.1">Франция</div><div style="font-size:11px;font-weight:600;color:{V["muted"]}">1936 · 14 провинций</div></div></div>'
     f'<button aria-label="Пауза" style="{glassA};width:52px;height:52px;border-radius:26px;display:flex;align-items:center;justify-content:center;color:{V["text"]};padding:0;cursor:pointer">{ic("pause",22)}</button></div>'
     f'<div style="position:absolute;left:16px;right:16px;bottom:128px;{glassA};border-radius:22px;padding:14px 16px;display:flex;align-items:center;gap:14px">'
     f'<div style="width:42px;height:42px;border-radius:14px;background:rgba(61,224,197,.14);color:{V["accent"]};display:flex;align-items:center;justify-content:center;flex:none">{ic("wave",24,"currentColor",2)}</div>'
     f'<div style="flex:1"><div style="font-size:15px;font-weight:800">Бургундия</div><div style="font-size:12px;font-weight:600;color:{V["muted"]};margin-top:2px">Проведите линию — волна захватит землю</div></div>'
     f'<div style="color:{V["muted"]}">{ic("x",20)}</div></div>'
     f'<div style="position:absolute;left:50%;bottom:28px;transform:translateX(-50%);{glassA};border-radius:34px;padding:6px;display:flex;gap:4px">'
     f'{dockbtn("cursor","Выбор")}{dockbtn("wave","Волна",True)}{dockbtn("layers","Слои")}{dockbtn("menu","Меню")}</div>')
    return HEAD("A2 · Карта · Midnight Atlas", A["font"]) + root(V, inner) + FOOT

# ===================== B: Ember Front =====================
B = dict(fontname="Onest", font="Onest", ocean="#0B0C10", land="#1A1C23", border="rgba(255,255,255,.20)", coast="rgba(255,255,255,.22)",
         pal=["#C0553A","#4E7F86","#5B6478","#86607A","#6C7F54","#96805A","#4A5568"], palop=0.52, accent="#FF9650",
         label="#F2E9E1", labelop=0.55, text="#F3F0EC", muted="#9A978F")
glassB = "background:rgba(20,21,26,.72);backdrop-filter:blur(18px);-webkit-backdrop-filter:blur(18px);border:1px solid rgba(255,255,255,.08);box-shadow:0 10px 30px rgba(0,0,0,.4)"

def b_main():
    V = B
    m = map_svg("b1", V, show_labels=False, show_front=False, style="position:absolute;inset:0;width:100%;height:100%;filter:saturate(.7) brightness(.5) blur(1.5px)")
    thumb = lambda pid, ci: map_svg(pid, V, show_labels=False, show_front=(ci==0), style="position:absolute;inset:0;width:100%;height:100%", vb=geo.thumb_vb())
    card = lambda x, w, h, y, op, title, sub, icn, thumbhtml, focus, right=False: (
        f'<div style="position:absolute;left:{x}px;top:{y}px;width:{w}px;height:{h}px;border-radius:30px;overflow:hidden;opacity:{op};background:#14161B;'
        f'border:1px solid {"rgba(255,150,80,.55)" if focus else "rgba(255,255,255,.08)"};box-shadow:{"0 24px 60px rgba(0,0,0,.6),0 0 0 1px rgba(255,150,80,.15)" if focus else "none"}">'
        f'<div style="position:absolute;left:0;right:0;top:0;height:{int(h*0.62)}px;overflow:hidden">{thumbhtml}<div style="position:absolute;inset:0;background:linear-gradient(180deg,rgba(20,22,27,0) 55%,#14161B 100%)"></div></div>'
        f'<div style="position:absolute;left:22px;right:22px;bottom:22px;display:{"block" if focus else "none"}"><div style="width:44px;margin-left:{"auto" if right else "0"};height:44px;border-radius:14px;background:rgba(255,150,80,.14);color:{V["accent"]};display:flex;align-items:center;justify-content:center;margin-bottom:12px">{ic(icn,24)}</div>'
        f'<div style="font-size:{22 if focus else 18}px;font-weight:800;letter-spacing:-.3px">{title}</div><div style="font-size:13px;font-weight:500;color:{V["muted"]};margin-top:4px">{sub}</div></div></div>')
    inner = (m + '<div style="position:absolute;inset:0;background:linear-gradient(180deg,rgba(11,12,16,.5),rgba(11,12,16,.9))"></div>'
     f'<div style="position:absolute;left:24px;right:20px;top:58px;display:flex;align-items:center;justify-content:space-between">'
     f'<div style="display:flex;align-items:center;gap:10px">{logo(34,V["accent"],"rgba(255,255,255,.5)")}<div style="font-size:15px;font-weight:800;letter-spacing:5px">TIDEMARK</div></div>'
     f'<button aria-label="Настройки" style="{glassB};width:46px;height:46px;border-radius:16px;display:flex;align-items:center;justify-content:center;color:{V["text"]};padding:0;cursor:pointer">{ic("sliders",21)}</button></div>'
     + card(-120, 230, 380, 170, .5, "Редактор", "Свои страны", "edit", thumb("b2", 9), False, True)
     + card(280, 230, 380, 170, .5, "Песочница", "Без правил", "map", thumb("b3", 9), False)
     + card(60, 270, 440, 130, 1, "Кампания", "Европа · 1936 · Франция", "flag", thumb("b4", 0), True)
     + f'<div style="position:absolute;left:0;right:0;top:596px;display:flex;justify-content:center;gap:8px"><div style="width:22px;height:6px;border-radius:3px;background:{V["accent"]}"></div><div style="width:6px;height:6px;border-radius:3px;background:rgba(255,255,255,.25)"></div><div style="width:6px;height:6px;border-radius:3px;background:rgba(255,255,255,.25)"></div></div>'
     f'<div style="position:absolute;left:20px;right:20px;bottom:34px;display:flex;gap:12px">'
     f'<button style="flex:1;height:68px;border-radius:24px;border:0;background:{V["accent"]};color:#2A1203;font:800 19px \'Onest\',sans-serif;display:flex;align-items:center;justify-content:center;gap:10px;cursor:pointer;box-shadow:0 10px 30px rgba(255,150,80,.3)">{ic("play",24,"#2A1203",2.2)}Играть</button>'
     f'<button aria-label="Сценарии" style="{glassB};width:68px;height:68px;border-radius:24px;display:flex;align-items:center;justify-content:center;color:{V["text"]};padding:0;cursor:pointer">{ic("grid",26)}</button></div>')
    return HEAD("B1 · Главный экран · Ember Front", B["font"]) + root(V, inner, "#0B0C10") + FOOT

def b_map():
    V = B
    m = map_svg("b5", V, show_labels=True, show_front=True)
    mini = lambda icn, lbl: f'<button aria-label="{lbl}" style="{glassB};width:48px;height:48px;border-radius:16px;display:flex;align-items:center;justify-content:center;color:{V["text"]};padding:0;cursor:pointer">{ic(icn,22)}</button>'
    chipB = lambda t, hl=False: f'<div style="height:32px;padding:0 14px;border-radius:16px;display:flex;align-items:center;font-size:12px;font-weight:700;background:{"rgba(255,150,80,.16)" if hl else "rgba(255,255,255,.07)"};color:{V["accent"] if hl else V["text"]}">{t}</div>'
    inner = (m + '<div style="position:absolute;inset:0;background:linear-gradient(180deg,rgba(11,12,16,.6) 0%,rgba(11,12,16,0) 16%)"></div>'
     f'<div style="position:absolute;left:16px;right:16px;top:56px;display:flex;align-items:center;justify-content:space-between">'
     f'{mini("menu","Меню")}'
     f'<div style="{glassB};height:48px;border-radius:24px;padding:0 6px;display:flex;align-items:center;gap:4px"><div style="width:36px;height:36px;display:flex;align-items:center;justify-content:center;color:{V["muted"]}">{ic("chevl",20)}</div><div style="font-size:18px;font-weight:800;min-width:56px;text-align:center">1936</div><div style="width:36px;height:36px;display:flex;align-items:center;justify-content:center;color:{V["muted"]}">{ic("chev",20)}</div></div>'
     f'{mini("pause","Пауза")}</div>'
     f'<div style="position:absolute;right:20px;bottom:246px;display:flex;flex-direction:column;align-items:center;gap:12px">{mini("undo","Отмена")}{mini("layers","Слои")}'
     f'<button aria-label="Захват линией" style="width:76px;height:76px;border-radius:28px;border:0;background:{V["accent"]};color:#2A1203;display:flex;align-items:center;justify-content:center;padding:0;cursor:pointer;box-shadow:0 0 0 6px rgba(255,150,80,.18),0 12px 34px rgba(255,150,80,.4)">{ic("wave",34,"#2A1203",2.2)}</button></div>'
     f'<div style="position:absolute;left:0;right:0;bottom:0;height:214px;{glassB};border-radius:32px 32px 0 0;border-bottom:0;padding:10px 22px 0">'
     f'<div style="width:40px;height:5px;border-radius:3px;background:rgba(255,255,255,.22);margin:0 auto 18px"></div>'
     f'<div style="display:flex;align-items:center;gap:14px"><div style="width:48px;height:48px;border-radius:16px;background:{V["pal"][0]};border:2px solid rgba(255,255,255,.65);flex:none"></div>'
     f'<div style="flex:1"><div style="font-size:21px;font-weight:800;letter-spacing:-.3px">Бургундия</div><div style="font-size:13px;font-weight:500;color:{V["muted"]};margin-top:2px">Провинция · Франция</div></div>'
     f'<div style="color:{V["muted"]}">{ic("x",22)}</div></div>'
     f'<div style="display:flex;gap:8px;margin-top:16px">{chipB("Своя земля",True)}{chipB("Соседи: 4")}{chipB("Побережье: нет")}</div>'
     f'<div style="margin-top:16px;font-size:13px;font-weight:500;color:{V["muted"]};line-height:1.4">Нажмите оранжевую кнопку и проведите линию по карте — фронт захвата расползётся от неё.</div></div>')
    return HEAD("B2 · Карта · Ember Front", B["font"]) + root(V, inner, "#0B0C10") + FOOT

# ===================== C: Graticule =====================
C = dict(fontname="Rubik", font="Rubik", ocean="#070B16", land="#121A2D", border="rgba(180,200,230,.26)", coast="rgba(198,242,78,.30)",
         pal=["#C6F24E","#6F8FB0","#A58FBF","#7FB09B","#C3A07A","#B07F8A","#5F7592"], palop=0.46, accent="#C6F24E",
         label="#CFE0F5", labelop=0.6, text="#E9F0FA", muted="#7F90AA")
glassC = "background:rgba(9,14,27,.7);backdrop-filter:blur(16px);-webkit-backdrop-filter:blur(16px);border:1px solid rgba(198,242,78,.22)"

def c_main():
    V = dict(C); 
    V["pal"] = ["#8CA847","#6F8FB0","#A58FBF","#7FB09B","#C3A07A","#B07F8A","#5F7592"]
    m = map_svg("c1", V, show_labels=False, show_front=False, under=graticule("#9FB4D8", .16), style="position:absolute;inset:0;width:100%;height:100%;filter:brightness(.85)")
    circ = lambda x, y, d, icn, lbl, solid=False: (
        f'<div style="position:absolute;left:{x-d/2}px;top:{y-d/2}px;width:{d}px;display:flex;flex-direction:column;align-items:center;gap:10px">'
        f'<button aria-label="{lbl}" style="width:{d}px;height:{d}px;border-radius:{d/2}px;border:{"0" if solid else "1.5px solid rgba(198,242,78,.5)"};background:{V["accent"] if solid else "rgba(9,14,27,.78)"};color:{"#12200A" if solid else V["accent"]};display:flex;align-items:center;justify-content:center;padding:0;cursor:pointer;'
        f'{"box-shadow:0 0 0 10px rgba(198,242,78,.12),0 0 0 22px rgba(198,242,78,.06),0 0 40px rgba(198,242,78,.35)" if solid else ""}">{ic(icn, 44 if solid else 28, "currentColor", 2.2 if solid else 1.8)}</button>'
        f'<div style="font-size:{15 if solid else 13}px;font-weight:{600 if solid else 500};color:{V["text"]}">{lbl}</div></div>')
    inner = (m + '<div style="position:absolute;inset:0;background:radial-gradient(120% 70% at 50% 100%,rgba(7,11,22,.95) 0%,rgba(7,11,22,.55) 40%,rgba(7,11,22,0) 70%),linear-gradient(180deg,rgba(7,11,22,.7),rgba(7,11,22,0) 22%)"></div>'
     f'<div style="position:absolute;left:24px;right:20px;top:60px;display:flex;align-items:center;justify-content:space-between">'
     f'<div style="display:flex;align-items:center;gap:10px">{logo(34,V["accent"],"rgba(255,255,255,.5)")}<div style="font-size:23px;font-weight:600;letter-spacing:-.3px">tidemark</div></div>'
     f'<button aria-label="Настройки" style="width:48px;height:48px;border-radius:24px;background:rgba(9,14,27,.7);border:1px solid rgba(255,255,255,.12);display:flex;align-items:center;justify-content:center;color:{V["text"]};padding:0;cursor:pointer">{ic("sliders",22)}</button></div>'
     f'<svg style="position:absolute;left:0;top:600px" width="390" height="244" viewBox="0 0 390 244" aria-hidden="true"><path d="M-10 150 Q195 20 400 150" fill="none" stroke="rgba(198,242,78,.2)" stroke-width="1" stroke-dasharray="2 6"/></svg>'
     + circ(195, 690, 104, "play", "Играть", True) + circ(62, 668, 66, "edit", "Редактор") + circ(328, 668, 66, "flag", "Сценарии")
     + f'<div style="position:absolute;left:0;right:0;bottom:26px;text-align:center;font-size:12px;font-weight:400;color:{V["muted"]}">Европа · 1936 · Франция</div>')
    return HEAD("C1 · Главный экран · Graticule", C["font"]) + root(V, inner) + FOOT

def c_map():
    V = dict(C)
    V["pal"] = ["#8CA847","#6F8FB0","#A58FBF","#7FB09B","#C3A07A","#B07F8A","#5F7592"]
    m = map_svg("c2", V, show_labels=True, show_front=True, under=graticule("#9FB4D8", .16))
    cx, cy = 390 - 24 - 36, 844 - 44 - 36      # FAB centre
    import math
    sats = []
    for ang, icn, lbl in [(180, "cursor", "Выбор"), (150, "wave", "Волна"), (120, "layers", "Слои"), (90, "pause", "Пауза")]:
        r = 124; x = cx + r * math.cos(math.radians(ang)); y = cy - r * math.sin(math.radians(ang))
        act = (icn == "wave")
        sats.append(f'<button aria-label="{lbl}" style="position:absolute;left:{x-27:.0f}px;top:{y-27:.0f}px;width:54px;height:54px;border-radius:27px;border:{"0" if act else "1px solid rgba(255,255,255,.16)"};background:{V["accent"] if act else "rgba(9,14,27,.82)"};color:{"#12200A" if act else V["text"]};display:flex;align-items:center;justify-content:center;padding:0;cursor:pointer;{"box-shadow:0 0 24px rgba(198,242,78,.45)" if act else ""}">{ic(icn,25,"currentColor",2)}</button>')
    inner = (m + '<div style="position:absolute;inset:0;background:linear-gradient(180deg,rgba(7,11,22,.7) 0%,rgba(7,11,22,0) 18%),radial-gradient(90% 40% at 100% 100%,rgba(7,11,22,.85),rgba(7,11,22,0))"></div>'
     f'<div style="position:absolute;left:22px;top:58px;display:flex;align-items:center;gap:12px"><div style="width:40px;height:40px;border-radius:20px;background:{V["pal"][0]};border:2px solid rgba(255,255,255,.75)"></div>'
     f'<div><div style="font-size:20px;font-weight:600;line-height:1.1">Франция</div><div style="font-size:12px;font-weight:400;color:{V["muted"]};margin-top:2px">Бургундия · 1936</div></div></div>'
     f'<button aria-label="Меню" style="position:absolute;right:20px;top:56px;width:48px;height:48px;border-radius:24px;background:rgba(9,14,27,.7);border:1px solid rgba(255,255,255,.12);display:flex;align-items:center;justify-content:center;color:{V["text"]};padding:0;cursor:pointer">{ic("menu",22)}</button>'
     f'<div style="position:absolute;left:20px;bottom:50px;width:150px;{glassC};border-radius:20px;padding:12px 14px;font-size:12px;font-weight:400;line-height:1.4;color:{V["text"]}"><span style="color:{V["accent"]};font-weight:600">Волна.</span> Проведите линию пальцем — захват расползётся от неё.</div>'
     f'<svg style="position:absolute;left:0;top:0" width="390" height="844" viewBox="0 0 390 844" aria-hidden="true"><path d="M{cx-124} {cy} A124 124 0 0 1 {cx} {cy-124}" fill="none" stroke="rgba(198,242,78,.28)" stroke-width="1" stroke-dasharray="2 5"/></svg>'
     + "".join(sats) +
     f'<button aria-label="Инструменты" style="position:absolute;left:{cx-36}px;top:{cy-36}px;width:72px;height:72px;border-radius:36px;border:0;background:{V["accent"]};color:#12200A;display:flex;align-items:center;justify-content:center;padding:0;cursor:pointer;box-shadow:0 0 0 8px rgba(198,242,78,.14),0 0 36px rgba(198,242,78,.4)">{ic("x",30,"currentColor",2.4)}</button>')
    return HEAD("C2 · Карта · Graticule", C["font"]) + root(V, inner) + FOOT

files = {
 "A1-Main.dc.html": a_main(), "A2-Map.dc.html": a_map(),
 "B1-Main.dc.html": b_main(), "B2-Map.dc.html": b_map(),
 "C1-Main.dc.html": c_main(), "C2-Map.dc.html": c_map(),
}
for n, s in files.items():
    open(os.path.join(OUT, n), "w", encoding="utf-8").write(s)
    print(n, len(s))
