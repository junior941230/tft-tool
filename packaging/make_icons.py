"""產生程式圖示與 MSIX 需要的各尺寸圖片。

用法：python packaging/make_icons.py
輸出：packaging/Assets/*.png、assets/icon.png（程式視窗圖示）
"""
import math
import os
from PIL import Image, ImageDraw

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "packaging", "Assets")
S = 1024  # 先畫大圖再縮小，邊緣比較平滑


def hexagon(cx, cy, r):
    return [(cx + r * math.cos(math.radians(60 * i - 90)), cy + r * math.sin(math.radians(60 * i - 90))) for i in range(6)]


def draw_icon(plate=True):
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    if plate:
        # 深色圓角底板，上下漸層
        grad = Image.new("RGBA", (S, S))
        gd = ImageDraw.Draw(grad)
        for y in range(S):
            t = y / S
            gd.line([(0, y), (S, y)], fill=(int(22 + 10 * t), int(30 + 12 * t), int(52 + 20 * t), 255))
        mask = Image.new("L", (S, S), 0)
        ImageDraw.Draw(mask).rounded_rectangle([0, 0, S - 1, S - 1], radius=S // 5, fill=255)
        img.paste(grad, (0, 0), mask)
    cx, cy = S / 2, S / 2 + 10
    # 金色六角形外框（棋盤格子）
    d.polygon(hexagon(cx, cy, 410), outline=(232, 184, 72, 255), width=44)
    # 三根上升的長條（統計）
    bars = [(-190, 210, (60, 190, 160)), (-40, 330, (150, 100, 230)), (110, 450, (232, 184, 72))]
    base = cy + 220
    w = 120
    for x, h, c in bars:
        d.rounded_rectangle([cx + x, base - h, cx + x + w, base], radius=24, fill=c + (255,))
    return img


def save(img, name, w, h=None):
    h = h or w
    if w == h:
        out = img.resize((w, h), Image.LANCZOS)
    else:
        # 寬版磁磚：圖示置中，左右留空
        out = Image.new("RGBA", (w, h), (0, 0, 0, 0))
        icon = img.resize((h, h), Image.LANCZOS)
        out.paste(icon, ((w - h) // 2, 0), icon)
    out.save(os.path.join(OUT, name))


def main():
    os.makedirs(OUT, exist_ok=True)
    plated = draw_icon(True)
    bare = draw_icon(False)
    for scale, k in [(100, 1), (200, 2)]:
        save(plated, f"StoreLogo.scale-{scale}.png", 50 * k)
        save(plated, f"Square44x44Logo.scale-{scale}.png", 44 * k)
        save(plated, f"Square150x150Logo.scale-{scale}.png", 150 * k)
        save(plated, f"Wide310x150Logo.scale-{scale}.png", 310 * k, 150 * k)
    for t in [16, 24, 32, 48, 256]:
        save(plated, f"Square44x44Logo.targetsize-{t}.png", t)
        # 工作列用的無底板版本
        save(bare, f"Square44x44Logo.targetsize-{t}_altform-unplated.png", t)
    # 商店頁面上傳用的 300x300 圖示
    save(plated, "StoreListing300.png", 300)
    os.makedirs(os.path.join(ROOT, "assets"), exist_ok=True)
    plated.resize((256, 256), Image.LANCZOS).save(os.path.join(ROOT, "assets", "icon.png"))
    print("ok", len(os.listdir(OUT)), "files")


if __name__ == "__main__":
    main()
