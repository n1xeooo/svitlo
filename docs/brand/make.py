"""Builds the pictures for the README. Needs only the standard library.

  SVITLO_BRAND=<dir> cargo test brand_shots -- --ignored
  python docs/brand/make.py <dir>

GitHub shows one README to everyone, but an SVG can pick its own text. <switch> alone is
not enough: it matches any language in the browser's list, so "English, Russian" would get
Russian. Chromium labels a bare reset button in the language of its interface, so there the
width of a hidden one decides first: Reset (5 letters), Скинути (7), Сбросить (8). Other
languages with 7 or 8 letters are told apart by <switch>. Other browsers use <switch> only.
"""
import base64, pathlib, re, struct, sys, zlib

OUT = pathlib.Path(__file__).parent
LIT, NIGHT, INK, PAPER, SLATE, RED = "#FFC526", "#1B1F27", "#1B1F27", "#F4F6FA", "#98A2B3", "#E5352B"
FONT = "font-family=\"'Segoe UI','SF Pro Display',Roboto,'Helvetica Neue',Arial,sans-serif\""
# Outages of a real day, in hours: the pattern of the whole brand.
OFF = [(9, 11), (15, 17.5), (21, 22.5)]


def png(raw, w, h):
    rows = bytearray()
    for y in range(h):
        rows.append(0)
        for i in range(y * w * 4, (y + 1) * w * 4, 4):
            b, g, r, a = raw[i:i + 4]
            rows += bytes(min(255, c * 255 // a) for c in (r, g, b)) + bytes([a]) if a else b"\0\0\0\0"
    chunk = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(bytes(rows), 9)) + chunk(b"IEND", b""))


def switch(uk, ru, en):
    return (f'<switch><g systemLanguage="uk">{uk}</g><g systemLanguage="ru">{ru}</g><g>{en}</g></switch>')


def text(x, y, size, fill, uk, ru, en, weight=400, anchor="start"):
    def one(s):
        lines = "".join(f'<tspan x="{x}" dy="{0 if i == 0 else size * 1.3:.0f}">{l}</tspan>' for i, l in enumerate(s.split("|")))
        return f'<text x="{x}" y="{y}" font-size="{size}" font-weight="{weight}" fill="{fill}" text-anchor="{anchor}">{lines}</text>'
    return switch(one(uk), one(ru), one(en))


CSS = """
.r{position:relative;width:100%;height:100%}
.b{position:absolute;left:0;top:0;visibility:hidden;margin:0;padding:0;border:0;font:20px monospace;anchor-name:--b}
.c{position:absolute;left:0;top:0;width:0}
.v{position:absolute;left:0;top:0;display:none}
.v svg{display:block;overflow:visible}
.uk{display:block}
@supports (-webkit-app-region:drag) and (width:anchor-size(--b width)){
.c{width:anchor-size(--b width);container-type:inline-size}
.uk{display:none}
@container (width<70px){.en{display:block}}
@container (70px<=width<86px){.uk{display:block}}
@container (86px<=width<100px){.ru{display:block}}
@container (width>=100px){.en{display:block}}
}"""


def svg(name, w, h, label, body):
    head = f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}" role="img" aria-label="{label}" {FONT}>'
    if "<switch>" in body:
        whole = r'<switch><g systemLanguage="uk">(.*?)</g><g systemLanguage="ru">(.*?)</g><g>(.*?)</g></switch>'
        defs = "".join(f'<g id="{l}">{re.sub(whole, lambda m: m[i], body, flags=re.S)}</g>' for i, l in enumerate(("uk", "ru", "en"), 1))
        use = lambda l, only=True: f'<use {f"""systemLanguage="{l}" """ if only else ""}href="#{l}"/>'
        pick = lambda cls, inner: (f'<div class="v {cls}"><svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}">{inner}</svg></div>')
        body = (f'<style>{CSS}</style><defs>{defs}</defs><foreignObject width="{w}" height="{h}"><div xmlns="http://www.w3.org/1999/xhtml" class="r">'
                '<input type="reset" class="b"/><div class="c">'
                + pick("uk", f'<switch>{use("uk")}{use("ru")}{use("en", False)}</switch>')
                + pick("ru", f'<switch>{use("ru")}{use("uk")}{use("en", False)}</switch>')
                + pick("en", use("en", False)) + "</div></div></foreignObject>")
        body = body.replace("<style>" + CSS, "<style>" + CSS.replace("&", "&amp;").replace("<", "&lt;"))
    (OUT / name).write_text(head + body + "</svg>\n", encoding="utf-8", newline="\n")


def day(w, h):
    s = f'<rect width="{w}" height="{h}" fill="{LIT}"/>'
    for a, b in OFF:
        s += f'<rect x="{a / 24 * w:.1f}" width="{(b - a) / 24 * w:.1f}" height="{h}" fill="{NIGHT}"/>'
    return s


def hero(shots):
    W, H = 1280, 440
    s = f'<clipPath id="c"><rect width="{W}" height="{H}" rx="20"/></clipPath><g clip-path="url(#c)">{day(W, H)}'
    s += f'<text x="52" y="222" font-size="124" font-weight="800" letter-spacing="-5" fill="{INK}">Svitlo</text>'
    s += text(58, 278, 27, INK, "Скільки ще буде світло,|видно на панелі задач", "Сколько ещё будет свет,|видно на панели задач",
              "See how long the power|will last, on your taskbar", 500)
    for a, b in OFF:
        for hour, anchor, dx in ((a, "start", 8), (b, "start", 8)):
            if hour in (22.5,):
                continue
            fill = LIT if hour == a else INK
            s += f'<text x="{hour / 24 * W + dx:.0f}" y="{H - 20}" font-size="16" font-weight="600" fill="{fill}" text-anchor="{anchor}">{int(hour)}:{int(hour % 1 * 60):02}</text>'
    img = lambda l: f'<image x="590" y="76" width="664" height="276" href="data:image/png;base64,{shots[l]}"/>'
    s += switch(img("uk"), img("ru"), img("en")) + "</g>"
    svg("hero.svg", W, H, "Svitlo: power outage countdown on the Windows taskbar", s)


def states():
    W, H = 1280, 250
    s = f'<rect width="{W}" height="{H}" rx="20" fill="{NIGHT}"/>'
    cols = [
        (52, LIT, ("8 год 24 хв", "8 ч 24 мин", "8h 24m"),
         ("Світло є.|Відлік до вимкнення", "Свет есть.|Отсчёт до отключения", "Power is on.|Counting down to the outage")),
        (470, RED, ("1 год 25 хв", "1 ч 25 мин", "1h 25m"),
         ("Світла немає.|Відлік до увімкнення", "Света нет.|Отсчёт до включения", "Power is off.|Counting down to its return")),
        (888, SLATE, ("&gt; 3 год", "&gt; 3 ч", "&gt; 3h"),
         ("До кінця графіка змін немає,|далі ще невідомо", "До конца графика без изменений,|дальше пока неизвестно", "No change until the schedule|ends; the rest is not known yet")),
    ]
    for x, color, big, small in cols:
        dot = LIT if color == SLATE else color
        s += f'<circle cx="{x + 17}" cy="84" r="17" fill="{dot}"/>'
        s += text(x + 50, 99, 44, "#FFFFFF", *big, weight=700) + text(x, 162, 22, "#C9CFDA", *small)
    svg("states.svg", W, H, "Yellow dot: power is on. Red dot: power is off. The time counts down to the change.", s)


def guide():
    W, H = 1280, 430
    s = f'<rect width="{W}" height="{H}" rx="20" fill="{PAPER}"/><path d="M640 48v{H - 96}" stroke="#D5DAE3" stroke-width="2"/>'
    s += text(52, 82, 30, INK, "Як встановити", "Как установить", "How to install", 700)
    steps = [("Збережіть Svitlo.exe у власну теку,|наприклад C:\\Svitlo", "Сохраните Svitlo.exe в отдельную папку,|например C:\\Svitlo", "Save Svitlo.exe to a folder of its own,|such as C:\\Svitlo"),
             ("Запустіть: індикатор з’явиться|біля годинника", "Запустите: индикатор появится|возле часов", "Run it: the indicator appears|next to the clock"),
             ("Клікніть по ньому, відкрийте|налаштування й виберіть чергу", "Кликните по нему, откройте|настройки и выберите очередь", "Click it, open the settings|and choose your queue")]
    for i, t in enumerate(steps):
        y = 150 + i * 92
        s += f'<circle cx="74" cy="{y + 6}" r="22" fill="{LIT}"/><text x="74" y="{y + 14}" font-size="22" font-weight="700" fill="{INK}" text-anchor="middle">{i + 1}</text>'
        s += text(116, y, 22, INK, *t)
    s += text(692, 82, 30, INK, "Що вміє", "Что умеет", "What it does", 700)
    can = [("Шкала на добу при наведенні,|завтрашня, щойно її опублікують", "Шкала на сутки при наведении,|завтрашняя, как только её опубликуют", "Shows the day on hover, and|tomorrow once it is published"),
           ("Термінові сповіщення перед змінами|й про аварійні відключення", "Срочные уведомления перед сменой|и об аварийных отключениях", "Urgent notifications before changes|and about emergency outages"),
           ("Українська, русский, English,|світла й темна теми", "Українська, русский, English,|светлая и тёмная темы", "Українська, русский, English,|light and dark themes"),
           ("Оновлюється сама", "Обновляется сама", "Updates itself")]
    for i, t in enumerate(can):
        y = 144 + i * 74
        s += f'<rect x="692" y="{y - 18}" width="8" height="{24 if i == 3 else 52}" rx="4" fill="{LIT}"/>' + text(720, y, 22, INK, *t)
    svg("guide.svg", W, H, "Save Svitlo.exe to its own folder, run it, click the indicator and choose your queue in the settings.", s)


def button():
    W, H = 460, 76
    s = f'<rect width="{W}" height="{H}" rx="14" fill="{LIT}"/>'
    s += f'<path d="M44 24v20m-9-8 9 9 9-9M33 53h22" fill="none" stroke="{INK}" stroke-width="4" stroke-linecap="round" stroke-linejoin="round"/>'
    s += text(76, 47, 24, INK, "Завантажити для Windows", "Скачать для Windows", "Download for Windows", 700)
    svg("download.svg", W, H, "Download for Windows", s)


def mark():
    """The sun of the app icon inside a day ring; the gaps are the outages."""
    import math
    def arc(a, b, color):
        p = lambda h: (128 + 104 * math.sin(h / 12 * math.pi), 128 - 104 * math.cos(h / 12 * math.pi))
        (x0, y0), (x1, y1) = p(a), p(b)
        return f'<path d="M{x0:.1f} {y0:.1f}A104 104 0 {int(b - a > 12)} 1 {x1:.1f} {y1:.1f}" fill="none" stroke="{color}" stroke-width="22"/>'
    edges = [0] + [h for o in OFF for h in o] + [24]
    s = "".join(arc(a, b, SLATE if i % 2 else LIT) for i, (a, b) in enumerate(zip(edges, edges[1:])))
    svg("mark.svg", 256, 256, "Svitlo", s + f'<circle cx="128" cy="128" r="62" fill="{LIT}"/>')


shots = {}
for f in pathlib.Path(sys.argv[1]).glob("*.bgra"):
    lang, w, h = re.match(r"(\w+)-(\d+)x(\d+)", f.stem).groups()
    shots[lang] = base64.b64encode(png(f.read_bytes(), int(w), int(h))).decode()
hero(shots), states(), guide(), button(), mark()
