"""Compares the brightness of screenshots with the reference.

    python3 tools/compare.py docs/shots/m03.png

Prints percentiles of brightness (0 to 255) and the average brightness of a 6x4 grid.
"""
import sys

from PIL import Image


def describe(path):
    image = Image.open(path).convert("L").resize((1200, 675), Image.BOX)
    values = sorted(image.get_flattened_data() if hasattr(image, "get_flattened_data") else image.getdata())
    marks = {p: values[min(len(values) - 1, len(values) * p // 100)] for p in (5, 25, 50, 75, 95, 99)}
    print(path)
    print("  " + "  ".join(f"p{p}={v}" for p, v in marks.items()))
    grid = image.resize((6, 4), Image.BOX)
    for y in range(4):
        print("  " + " ".join(f"{grid.getpixel((x, y)):4}" for x in range(6)))


for path in ["docs/reference.png", *sys.argv[1:]]:
    describe(path)
