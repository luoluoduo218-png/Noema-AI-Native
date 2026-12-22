"""Generate 50 deterministic atomic scenes and 15 multi-beat engineering fixtures, across five fields."""
import argparse
import json
import math
from pathlib import Path

TOPICS = ("linear", "calculus", "probability", "geometry", "algebra")
TITLES = ("Matrix maps", "Curves and tangents", "Binomial distribution", "Regular polygons", "Perfect squares")

def points(ps):
    return json.dumps([[round(x, 7), round(y, 7)] for x, y in ps], separators=(",", ":"))

def problem(topic, i):
    if topic == 0:
        matrix = [[1 + i % 3, 1], [0, 2]]
        target = "v"
        world = f"mat A = {json.dumps(matrix)}\n vec v = [1, {i+1}]"
        picture, eq = "[grid_2d(), v]", f"(A * v == w)"
        world += f"\n vec w = [{matrix[0][0]+i+1},{2*(i+1)}]"
        caption = f"Watch how the vector (1, {i+1}) changes direction."
    elif topic == 1:
        a = i + 1
        ps = [(x / 8, a * (x / 8) ** 2 / 5) for x in range(-16, 17)]
        target = "curve1"
        world = f"curve curve1 = {points(ps)}\n curve tangent = {points([(-1,-3*a/5),(2,3*a/5)])}"
        picture, eq = "[grid_2d(), curve1, tangent]", f"(y == {a} * x^2 / 5)"
        caption = "Compare the slopes at x = 1."
    elif topic == 2:
        n = 3+i
        ps = [(k, math.comb(n,k)/2**n) for k in range(n+1)]
        target = "mass"
        world = f"curve mass = {points(ps)}"
        picture, eq = "[grid_2d(), mass]", f"(n == {n})"
        caption = f"Toss a fair coin {n} times. Compare head counts."
    elif topic == 3:
        n = 3+i
        target = "polygon"
        ps = [(math.cos(2*math.pi*k/n), math.sin(2*math.pi*k/n)) for k in range(n)]
        world = f"curve polygon = {points(ps+[ps[0]])}"
        picture, eq = "[grid_2d(), polygon]", f"(theta == 2 * pi / {n})"
        caption = f"Inspect the central angles of a regular {n}-gon."
    else:
        n = i+1
        target = "square"
        side = n + 2
        world = (f"scalar x = 2\n curve square = {points([(0,0),(side,0),(side,side),(0,side),(0,0)])}"
                 f"\n curve vertical = {points([(2,0),(2,side)])} @role(contrast)"
                 f"\n curve horizontal = {points([(0,2),(side,2)])} @role(contrast)")
        picture, eq = "[grid_2d(), square, vertical, horizontal]", f"((x + {n})^2 == x^2 + {2*n} * x + {n*n})"
        caption = f"The lines meet at (2, 2). The areas are 4, {2*n}, {2*n}, {n*n}."
    return world, picture, eq, caption, target

def lesson(topic, i, gold=False):
    world, picture, eq, caption, target = problem(topic, i)
    template = ("split_canvas_derivation(65%,35%)","top_formula_bottom_visual","side_by_side_matrix_geo")[i % 3]
    slots = (("canvas","derivation"),("visual","formula"),("geometry","matrix"))[i % 3]
    action = "transform(grid_2d, by: @A)" if topic==0 else f"focus([@{target}], backdrop: dim)"
    setup = f'''  beat setup (template: {template}, phrasing: Setup) {{
    slot.{slots[0]}: {picture}
    slot.{slots[1]}: statement = {eq}
    caption: "{caption}"
    cue observe {{ {action} }}
  }}'''
    beats = [setup]
    if topic==0:
        picture=picture.replace("grid_2d()", "grid_2d(transformed: @A)")
    if gold:
        for beat, phrase, text in [
            ("explore","Build",f"Find a reference point in {TITLES[topic]}."),
            ("explain","Reveal",caption),
            ("recall","Settle",f"Revisit {TITLES[topic]}. Express the invariant.")]:
            beats.append(f'''  beat {beat} (template: {template}, phrasing: {phrase}) {{
    slot.{slots[0]}: {picture}
    slot.{slots[1]}: statement
    caption: "{text}"
    cue read_{beat} {{ focus([@{target}], backdrop: dim) }}
  }}''')
    elif i % 2:
        beats.append(f'''  beat recall (template: full_canvas_stage, phrasing: Settle) {{
    slot.canvas: {picture}
    cue recall_fact {{ focus([@{target}], backdrop: dim) }}
  }}''')
    return f'dsl_version = "0.2"\nscene "{TOPICS[topic]}_{i:02}" (seed: {i+11}, aspect: 16:9) {{\n  world {{\n    {world}\n  }}\n' + "\n".join(beats) + "\n}\n"

def main():
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument("output",type=Path);args=parser.parse_args()
    args.output.mkdir(exist_ok=True,parents=True)
    (args.output/"scope.json").write_text(json.dumps({"bench50":"engineering","gold15":"legacy name, engineering only","learning_outcomes":None},indent=2)+"\n")
    for topic,name in enumerate(TOPICS):
        for group,n in [("bench50",10),("gold15",3)]:
            folder=args.output/group;folder.mkdir(exist_ok=True,parents=True)
            for i in range(n):
                (folder/f"{name}_{i:02}.noema").write_text(lesson(topic,i,group=="gold15"), encoding="utf-8")
if __name__=="__main__":
    main()
