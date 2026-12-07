"""Counts the design values the island's CSS uses (UI audit).
   python3 -I docs/ui/audit/tokens.py windows/src/style.css windows/src/views/glass.css windows/src/views/toast.css"""
import re, sys
from collections import Counter

css = "".join(open(p, encoding="utf-8").read() for p in sys.argv[1:])
css = re.sub(r"/\*.*?\*/", "", css, flags=re.S)
decls = re.findall(r"([a-z-]+)\s*:\s*([^;{}]+)", css)
px = lambda v: re.findall(r"-?\d*\.?\d+px", v)
out = {k: Counter() for k in ["font-size", "font-weight", "line-height", "radius", "gap", "padding", "margin", "duration", "easing", "hex", "rgba", "shadow", "blur"]}
for prop, val in decls:
    v = val.strip()
    if prop == "font":
        m = re.match(r"(?:(italic)\s+)?(\d{3})?\s*(\d*\.?\d+px)(?:/(\S+))?", v)
        if m:
            if m.group(2): out["font-weight"][m.group(2)] += 1
            out["font-size"][m.group(3)] += 1
            if m.group(4): out["line-height"][m.group(4)] += 1
    elif prop == "font-size": out["font-size"].update(px(v) or [v])
    elif prop == "font-weight": out["font-weight"][v] += 1
    elif prop == "line-height": out["line-height"][v] += 1
    elif prop.startswith("border") and "radius" in prop: out["radius"].update(px(v) or [v])
    elif prop in ("gap", "row-gap", "column-gap"): out["gap"].update(px(v))
    elif prop.startswith("padding"): out["padding"].update(x for x in px(v) if x not in ("0px",))
    elif prop.startswith("margin"): out["margin"].update(px(v))
    elif prop in ("transition", "animation", "transition-duration", "animation-duration"):
        out["duration"].update(re.findall(r"\d*\.?\d+m?s\b", v))
        out["easing"].update(re.findall(r"cubic-bezier\([^)]*\)|\bease(?:-in-out|-in|-out)?\b|\blinear\b", v))
    elif prop == "box-shadow": out["shadow"][v] += 1
    elif "backdrop-filter" in prop or prop == "filter": out["blur"].update(re.findall(r"blur\([^)]*\)", v))
    for h in re.findall(r"#[0-9a-fA-F]{6}\b|#[0-9a-fA-F]{3}\b", v): out["hex"][h.lower()] += 1
    for r in re.findall(r"rgba?\([^)]*\)", v): out["rgba"][re.sub(r"\s+", "", r)] += 1
for k, c in out.items():
    top = "  ".join(f"{v}×{n}" for v, n in c.most_common(18 if k not in ("shadow",) else 0))
    print(f"{k}: {len(c)} distinct" + (f"  —  {top}" if top else ""))
