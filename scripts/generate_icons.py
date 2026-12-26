#!/usr/bin/env python3
"""
Generate LUNA Focus Fader application & tray icons.

Design concept:
- Transparent background (pure geometric silhouette, no boxed tile).
- Matte obsidian black base with sharp, luminous white accents that stay crisp
  on both dark and light Windows taskbars even at 16x16 / 32x32.
- Motif: "Audio Fade" — three bold descending black bars with sleek white
  energy tips tapering off into a quiet fading fourth echo dot.
"""

from pathlib import Path
from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
ICONS_DIR = ROOT / "src-tauri" / "icons"


def render_icon(size: int, paused: bool = False) -> Image.Image:
    scale = 4
    w = size * scale
    h = size * scale
    img = Image.new("RGBA", (w, h), (0, 0, 0, 0))

    # Balanced horizontal centering for 3 bars + 1 echo dot inside [0.06 .. 0.94]
    bar_w = 0.175
    dot_d = 0.145
    gap = 0.062
    total_w = 3 * bar_w + 3 * gap + dot_d  # 0.525 + 0.186 + 0.145 = 0.856
    start_x = (1.0 - total_w) / 2.0        # 0.072 -> ends at 0.928 (perfectly centered)

    bottom_y = 0.88
    radius = max(scale * 2, int(round(w * 0.052)))
    rim_w = max(scale, int(round(w * 0.022)))

    # (x_norm, height_norm, body_alpha, rim_alpha, tip_alpha)
    bars = [
        (start_x + 0 * (bar_w + gap), 0.76, 255, 240, 255),
        (start_x + 1 * (bar_w + gap), 0.55, 245, 205, 225),
        (start_x + 2 * (bar_w + gap), 0.35, 220, 165, 180),
    ]

    for (x_norm, h_norm, body_alpha, rim_alpha, tip_alpha) in bars:
        x0 = int(round(x_norm * w))
        x1 = int(round((x_norm + bar_w) * w))
        y1 = int(round(bottom_y * h))
        y0 = int(round((bottom_y - h_norm) * h))

        bar_layer = Image.new("RGBA", (w, h), (0, 0, 0, 0))
        d = ImageDraw.Draw(bar_layer)

        # Matte obsidian monolith bar with refined silver-white hairline rim
        d.rounded_rectangle(
            [x0, y0, x1, y1],
            radius=radius,
            fill=(15, 17, 21, body_alpha),
            outline=(236, 240, 246, rim_alpha),
            width=rim_w,
        )

        # Sharp horizontal white energy cap near the top (matte-hardware LED vibe,
        # not glossy glass), plus subtle fade trail underneath
        pad_x = rim_w + max(scale, int(round(w * 0.022)))
        pad_top = rim_w + max(scale, int(round(w * 0.024)))
        tx0 = x0 + pad_x
        tx1 = x1 - pad_x
        ty0 = y0 + pad_top
        tip_h = max(scale * 2, int(round(w * 0.044)))
        ty1 = min(y1 - pad_top, ty0 + tip_h)

        if tx1 > tx0 and ty1 > ty0:
            # Solid crisp white LED bar at top
            d.rounded_rectangle(
                [tx0, ty0, tx1, ty1],
                radius=max(scale, tip_h // 2),
                fill=(255, 255, 255, tip_alpha),
            )
            # Second thinner fading echo bar right below (only if bar is tall enough)
            sub_y0 = ty1 + max(scale, int(round(w * 0.026)))
            sub_h = max(scale, int(round(w * 0.020)))
            sub_y1 = sub_y0 + sub_h
            if sub_y1 < y1 - pad_top * 2:
                d.rounded_rectangle(
                    [tx0, sub_y0, tx1, sub_y1],
                    radius=max(1, sub_h // 2),
                    fill=(255, 255, 255, int(tip_alpha * 0.34)),
                )

        img = Image.alpha_composite(img, bar_layer)

    # 4th element: quiet fading resonance dot at bottom-right
    dot_x0 = int(round((start_x + 3 * (bar_w + gap)) * w))
    dot_px = int(round(dot_d * w))
    dot_y1 = int(round(bottom_y * h))
    dot_y0 = dot_y1 - dot_px

    dot_layer = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    dd = ImageDraw.Draw(dot_layer)
    dd.ellipse(
        [dot_x0, dot_y0, dot_x0 + dot_px, dot_y1],
        fill=(22, 25, 31, 180),
        outline=(236, 240, 246, 175),
        width=max(scale, int(round(w * 0.020))),
    )
    inner_margin = int(round(dot_px * 0.31))
    dd.ellipse(
        [
            dot_x0 + inner_margin,
            dot_y0 + inner_margin,
            dot_x0 + dot_px - inner_margin,
            dot_y1 - inner_margin,
        ],
        fill=(255, 255, 255, 195),
    )
    img = Image.alpha_composite(img, dot_layer)

    if paused:
        # Slightly dim main bars and add bold high-contrast pause badge at top-right
        r, g, b, a = img.split()
        a = a.point(lambda v: int(v * 0.58))
        img = Image.merge("RGBA", (r, g, b, a))

        badge = Image.new("RGBA", (w, h), (0, 0, 0, 0))
        bd = ImageDraw.Draw(badge)
        bx0, by0, bx1, by1 = int(w * 0.50), int(h * 0.06), int(w * 0.94), int(h * 0.50)
        bd.ellipse(
            [bx0, by0, bx1, by1],
            fill=(16, 18, 22, 252),
            outline=(255, 255, 255, 255),
            width=max(scale, int(w * 0.030)),
        )
        pw = max(scale, int((bx1 - bx0) * 0.16))
        ph_pad = int((by1 - by0) * 0.27)
        cx = (bx0 + bx1) // 2
        gap_p = max(scale, int((bx1 - bx0) * 0.095))
        bd.rounded_rectangle(
            [cx - gap_p - pw, by0 + ph_pad, cx - gap_p, by1 - ph_pad],
            radius=max(1, pw // 3),
            fill=(255, 255, 255, 255),
        )
        bd.rounded_rectangle(
            [cx + gap_p, by0 + ph_pad, cx + gap_p + pw, by1 - ph_pad],
            radius=max(1, pw // 3),
            fill=(255, 255, 255, 255),
        )
        img = Image.alpha_composite(img, badge)

    return img.resize((size, size), Image.Resampling.LANCZOS)


def write_svg(path: Path) -> None:
    svg = """<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" fill="none">
  <!-- Bar 1 -->
  <rect x="37" y="61" width="90" height="389" rx="27" fill="#0F1115" stroke="#ECF0F6" stroke-opacity="0.94" stroke-width="11"/>
  <rect x="59" y="84" width="46" height="23" rx="11" fill="#FFFFFF"/>
  <rect x="59" y="120" width="46" height="10" rx="5" fill="#FFFFFF" fill-opacity="0.34"/>
  <!-- Bar 2 -->
  <rect x="158" y="169" width="90" height="281" rx="27" fill="#0F1115" fill-opacity="0.96" stroke="#ECF0F6" stroke-opacity="0.80" stroke-width="11"/>
  <rect x="180" y="192" width="46" height="23" rx="11" fill="#FFFFFF" fill-opacity="0.88"/>
  <rect x="180" y="228" width="46" height="10" rx="5" fill="#FFFFFF" fill-opacity="0.30"/>
  <!-- Bar 3 -->
  <rect x="280" y="271" width="90" height="179" rx="27" fill="#0F1115" fill-opacity="0.86" stroke="#ECF0F6" stroke-opacity="0.65" stroke-width="11"/>
  <rect x="302" y="294" width="46" height="23" rx="11" fill="#FFFFFF" fill-opacity="0.71"/>
  <rect x="302" y="330" width="46" height="10" rx="5" fill="#FFFFFF" fill-opacity="0.24"/>
  <!-- Fading Echo Dot -->
  <circle cx="438" cy="413" r="37" fill="#16191F" fill-opacity="0.71" stroke="#ECF0F6" stroke-opacity="0.69" stroke-width="10"/>
  <circle cx="438" cy="413" r="14" fill="#FFFFFF" fill-opacity="0.76"/>
</svg>
"""
    path.write_text(svg, encoding="utf-8")


def main() -> None:
    ICONS_DIR.mkdir(parents=True, exist_ok=True)

    sizes = {
        "32x32.png": 32,
        "128x128.png": 128,
        "128x128@2x.png": 256,
        "icon.png": 512,
    }
    for filename, sz in sizes.items():
        render_icon(sz, paused=False).save(ICONS_DIR / filename, format="PNG")

    render_icon(32, paused=False).save(ICONS_DIR / "tray-active.png", format="PNG")
    render_icon(32, paused=True).save(ICONS_DIR / "tray-paused.png", format="PNG")

    base_256 = render_icon(256, paused=False)
    ico_frames = [render_icon(s, paused=False) for s in [16, 24, 32, 48, 64, 128, 256]]
    base_256.save(
        ICONS_DIR / "icon.ico",
        format="ICO",
        append_images=ico_frames[:-1],
        sizes=[(s, s) for s in [256, 16, 24, 32, 48, 64, 128]],
    )

    paused_64 = render_icon(64, paused=True)
    paused_frames = [render_icon(s, paused=True) for s in [16, 24, 32, 48, 64]]
    paused_64.save(
        ICONS_DIR / "tray-paused.ico",
        format="ICO",
        append_images=paused_frames[:-1],
        sizes=[(s, s) for s in [64, 16, 24, 32, 48]],
    )

    write_svg(ICONS_DIR / "icon.svg")
    print(f"Generated refined icons in {ICONS_DIR}")


if __name__ == "__main__":
    main()
