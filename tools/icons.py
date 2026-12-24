# MacTahoe 아이콘 테마(GPL-3.0)의 SVG로 Windows 시스템 아이콘(.ico)을 만든다.
# 쓴 원본만 assets/icons-src에 모아 두며, 이 폴더가 GPL이 요구하는 소스다.
# 사용법: python tools/icons.py [처음 한 번만: 받은 MacTahoe-icon-theme의 src 폴더]   (pillow, resvg_py 필요)
import io, os, shutil, sys
from PIL import Image
import resvg_py

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "assets")
SRC, OUT = os.path.join(ROOT, "icons-src"), os.path.join(ROOT, "icons")
SIZES = [16, 20, 24, 32, 40, 48, 64, 96, 256]
FIND = ["places/scalable", "devices/scalable", "mimes/scalable", "apps/scalable"]

# 폴더에 눌러 새긴 듯한 무늬. 좌표는 folder.svg의 16.933 상자다.
MARK = '<g fill="none" stroke="#4a8fbf" stroke-width=".62" stroke-linecap="round" stroke-linejoin="round" opacity=".8">%s</g>'
FOLDER = {
    "search": MARK % '<circle cx="8" cy="8.9" r="2"/><path d="M9.5 10.4l1.7 1.7"/>',
    "fonts": MARK % '<path d="M6.3 12l2.17-5.6L10.64 12M7.1 10.1h2.74"/>',
    "links": MARK % '<path d="M7.7 11h-1a1.75 1.75 0 0 1 0-3.5h1M9.25 7.5h1a1.75 1.75 0 0 1 0 3.5h-1M7.2 9.25h2.6"/>',
    "contacts": MARK % '<circle cx="8.47" cy="7.9" r="1.35"/><path d="M5.8 12c.2-1.7 1.3-2.5 2.67-2.5s2.47.8 2.67 2.5"/>',
}
# 오른쪽 아래 배지. 좌표는 0~64 상자다.
LOCK = '<path d="M44.5 46v-5a5.5 5.5 0 0 1 %s" fill="none" stroke="#6b6f76" stroke-width="3" stroke-linecap="round"/><rect x="40" y="45" width="20" height="15" rx="3.5" fill="%s"/><circle cx="50" cy="52.5" r="2.2" fill="#fff"/>'
BADGE = {
    "locked": LOCK % ("11 0v5", "#f5a623"),
    "unlocked": LOCK % ("10.6-1.8", "#8e939b"),
    "warning": '<path d="M50 39.5l11 19.5a1.4 1.4 0 0 1-1.2 2H40.2a1.4 1.4 0 0 1-1.2-2z" fill="#ffcc00" stroke="#fff" stroke-width="1.5"/><path d="M50 46.5v7M50 57v.2" stroke="#3a3a3c" stroke-width="2.6" stroke-linecap="round"/>',
    "off": '<circle cx="50" cy="50" r="11" fill="#ff3b30" stroke="#fff" stroke-width="1.5"/><path d="M46 46l8 8M54 46l-8 8" stroke="#fff" stroke-width="2.8" stroke-linecap="round"/>',
    "check": '<circle cx="50" cy="50" r="11" fill="#34c759" stroke="#fff" stroke-width="1.5"/><path d="M45 50.5l3.6 3.6 6.6-7.4" fill="none" stroke="#fff" stroke-width="2.8" stroke-linecap="round" stroke-linejoin="round"/>',
}

# 그림 이름 → imageres.dll 번호. `folder:무늬`, `그림+배지`로 겹쳐 그린다.
IMAGERES = {
    "folder": [3, 5, 9, 10, 162, 166, 190, 1001, 1014, 5325], "folder-open": [4], "front": [6],
    "folder:search": [18, 1025], "folder:fonts": [77, 129], "folder:links": [185], "folder:contacts": [181],
    "folder-public": [73, 74, 143, 178], "folder-music": [108, 1004], "folder-documents": [112, 1002],
    "folder-images": [113, 1003], "folder-videos": [189, 1005], "folder-bookmark": [115, 1020],
    "folder-download": [184], "folder-games": [186], "folder-templates": [198], "folder-library": [1023],
    "folder-cloud": [1040], "user-desktop": [110, 183], "user-home": [123],
    "user-trash-full": [54], "user-trash": [55],
    "drive-removable-media": [28, 29, 42, 43, 44, 58, 75, 91], "drive-optical": [30, 37],
    "drive-harddisk": [32, 35], "drive-harddisk-root": [36],
    "network-server": [33], "network-server+off": [31],
    "drive-harddisk+unlocked": [1030, 1035], "drive-harddisk+locked": [1031, 1036], "drive-harddisk+warning": [1032, 1037],
    "drive-harddisk-root+unlocked": [1033], "drive-harddisk-root+warning": [1034],
    "media-dvd": [38, 39, 40, 41, 56, 135, 136, 138, 172, 173], "media-cdr": [62, 64],
    "media-optical": [61, 63, 139, 140, 141, 142], "media-cdrom-audio": [85, 137, 180],
    "computer-laptop": [109], "network_fs": [25, 120, 152],
    "printer": [51, 52, 53, 76], "printer+check": [48, 49, 50], "scanner": [95],
    "camera-photo": [57], "camera-video": [46], "phone": [47, 93], "multimedia-player": [66],
    "gnome-dev-media-sdmmc": [60], "gnome-dev-media-cf": [96], "memory": [34], "input-keyboard": [182],
    "preferences-system": [27], "office-contact": [88, 1029, 5203],
    "application-blank": [2], "text-x-generic": [19, 102], "application-document": [90],
    "application-x-executable": [15], "application-x-sharedlib": [67], "application-x-shellscript": [68], "application-x-bat": [69],
    "image-x-generic": [21, 70, 71, 72, 83, 122, 132], "audio-x-generic": [22, 131, 1026], "application-x-kdenlivetitle": [23, 133, 134],
    "font-x-generic": [124, 125, 126, 127, 128, 158, 159, 160], "application-x-zip": [174, 175],
    "message-rfc822": [20], "application-x-cd-image": [5205],
}
OTHER = {
    "zipfldr.dll": {"application-x-zip": [101]},
    "shell32.dll": {
        "application-blank": [1], "text-x-generic": [2], "application-x-executable": [3], "folder": [4], "folder-open": [5],
        "drive-removable-media": [6, 7, 8], "drive-harddisk": [9], "network-server": [10], "network-server+off": [11], "drive-optical": [12],
        "computer-laptop": [16], "printer": [17], "network_fs": [18], "user-trash": [32], "user-trash-full": [33],
    },
}

# Dock 전용 앱 그림. 어느 앱에 쓸지는 crates/app/src/look.rs가 정한다. (apps, notes는 직접 그린 그림)
DOCK = """apps notes file-manager microsoft-edge google-chrome firefox brave opera vivaldi internet-mail ms-outlook ms-word ms-excel ms-powerpoint ms-onenote
ms-office teams-for-linux shotwell accessories-camera preferences-kde-connect gnome-todo gnome-music applications-games softwarecenter preferences-system calc
preferences-system-time indicator-weather Terminal accessories-text-editor gnome-paint accessories-screenshot gnome-sound-recorder utilities-system-monitor help copilot
newsflash discord visual-studio-code steam spotify-client kakaotalk notion slack whatsapp telegram Zoom obs claude vlc figma github-desktop blender
filezilla qbittorrent obsidian postman pycharm idea webstorm rider clion goland android-studio battlenet minecraft roblox unityhub unreal-editor zed""".split()

def app(name, theme):
    kept = os.path.join(SRC, "dock", name + ".svg")
    at = name
    for _ in range(6):
        if not theme or os.path.isfile(kept) and name in ("apps", "notes"):
            break
        p = os.path.join(theme, "apps/scalable", at + ".svg")
        if os.path.isfile(p) and os.path.getsize(p) > 200:
            shutil.copyfile(p, kept)
            break
        # 다른 이름은 links 폴더에 심볼릭 링크로 들어 있다.
        at = os.path.basename(os.readlink(os.path.join(theme, "../links/apps/scalable", at + ".svg")))[:-4]
    return open(kept, encoding="utf-8").read()

def source(name, theme):
    kept = os.path.join(SRC, name + ".svg")
    if theme:
        for d in FIND:
            p = os.path.join(theme, d, name + ".svg")
            # 깃의 심볼릭 링크는 내용이 경로인 작은 파일로 풀린다.
            for _ in range(4):
                if not os.path.isfile(p) or os.path.getsize(p) > 200:
                    break
                p = os.path.normpath(os.path.join(os.path.dirname(p), open(p, encoding="utf-8").read().strip()))
            if os.path.isfile(p):
                shutil.copyfile(p, kept)
                break
    return open(kept, encoding="utf-8").read()

def draw(svg, size):
    return Image.open(io.BytesIO(bytes(resvg_py.svg_to_bytes(svg_string=svg, width=size, height=size)))).convert("RGBA")

def picture(name, size, theme):
    if name == "front":  # 폴더 미리 보기에서 내용물을 덮는 앞면
        im = draw(source("folder", theme), size)
        im.paste((0, 0, 0, 0), (0, 0, size, round(size * 0.52)))
        return im
    base, _, badge = name.partition("+")
    base, _, mark = base.partition(":")
    svg = source(base, theme)
    if mark:
        svg = svg.replace("</svg>", FOLDER[mark] + "</svg>")
    im = draw(svg, size)
    if badge:
        im.alpha_composite(draw(f'<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64">{BADGE[badge]}</svg>', size))
    return im

def main():
    theme = sys.argv[1] if len(sys.argv) > 1 else None
    os.makedirs(os.path.join(SRC, "dock"), exist_ok=True)
    shutil.rmtree(OUT, ignore_errors=True)
    os.makedirs(os.path.join(OUT, "dock"))
    for name in DOCK:
        draw(app(name, theme), 256).save(os.path.join(OUT, "dock", name + ".png"), optimize=True)
    done = {}
    for module, table in {"imageres.dll": IMAGERES, **OTHER}.items():
        os.makedirs(os.path.join(OUT, module))
        for name, ids in table.items():
            if name not in done:
                pics = [picture(name, s, theme) for s in SIZES]
                b = io.BytesIO()
                pics[-1].save(b, "ICO", sizes=[(s, s) for s in SIZES], append_images=pics[:-1])
                done[name] = b.getvalue()
            for i in ids:
                with open(os.path.join(OUT, module, f"{i}.ico"), "wb") as f:
                    f.write(done[name])

if __name__ == "__main__":
    main()
