"""STP 본문에서 부품별 사용자 속성(파라미터)을 읽는다."""
import re

_S = r"'((?:[^']|'')*)'"
_HEAD = re.compile(r"#(\d+)\s*=\s*(PROPERTY_DEFINITION|PROPERTY_DEFINITION_REPRESENTATION|PRODUCT_DEFINITION|PRODUCT_DEFINITION_FORMATION|PRODUCT_DEFINITION_FORMATION_WITH_SPECIFIED_SOURCE|PRODUCT_DEFINITION_WITH_ASSOCIATED_DOCUMENTS|PRODUCT)\s*\(((?:[^';]|'(?:[^']|'')*')*)\)\s*;")

def decode(s):
    s = s.replace("''", "'")
    s = re.sub(r"\\X2\\([0-9A-Fa-f]+)\\X0\\", lambda m: bytes.fromhex(m[1]).decode("utf-16-be", "replace"), s)
    s = re.sub(r"\\X4\\([0-9A-Fa-f]+)\\X0\\", lambda m: bytes.fromhex(m[1]).decode("utf-32-be", "replace"), s)
    s = re.sub(r"\\X\\([0-9A-Fa-f]{2})", lambda m: chr(int(m[1], 16)), s); s = re.sub(r"\\S\\(.)", lambda m: chr(ord(m[1]) + 128), s)
    return s.replace("\\\\", "\\")

def read_attributes(path):
    """{제품 이름: {속성: 값}}. 같은 이름의 제품끼리 값이 다르면 잘못 붙지 않도록 뺀다."""
    with open(path, "rb") as f: b = f.read()
    try: t = b.decode("utf-8")
    except UnicodeDecodeError: t = b.decode("cp949", "replace")
    if "PROPERTY_DEFINITION_REPRESENTATION" not in t: return {}
    E = {}
    for m in _HEAD.finditer(t): E.setdefault(m[2].replace("_WITH_SPECIFIED_SOURCE", "").replace("_WITH_ASSOCIATED_DOCUMENTS", ""), {})[m[1]] = m[3]
    prop = {}
    for i, a in E.get("PROPERTY_DEFINITION", {}).items():
        m = re.match(rf"\s*{_S}\s*,\s*(?:{_S}|\$)\s*,\s*#(\d+)", a)
        if m and m[3] in E.get("PRODUCT_DEFINITION", {}) and "validation" not in (m[1] + (m[2] or "")).lower(): prop[i] = (decode(m[1]), m[3])
    if not prop: return {}
    link = [(prop[q[0]], q[1]) for q in (re.findall(r"#(\d+)", a)[:2] for a in E.get("PROPERTY_DEFINITION_REPRESENTATION", {}).values()) if len(q) == 2 and q[0] in prop]
    def bodies(ids):
        out = {}; ids = set(ids)
        for m in re.finditer(r"#(\d+)\s*=", t):
            if m[1] in ids and m[1] not in out:
                q = re.compile(r"(?:[^';]|'(?:[^']|'')*')*").match(t, m.end()); out[m[1]] = q[0].strip()
                if len(out) == len(ids): break
        return out
    reps = bodies(r for _, r in link); items = {r: re.findall(r"#(\d+)", (re.search(r"\(\s*(?:'(?:[^']|'')*')\s*,\s*\(([^)]*)\)", s) or [0, ""])[1]) for r, s in reps.items()}; vals = bodies(i for v in items.values() for i in v)
    def value(s):
        if "VALIDATION" in s: return None
        m = re.search(rf"DESCRIPTIVE_REPRESENTATION_ITEM\s*\(\s*{_S}\s*,\s*{_S}", s)
        if m: return decode(m[2])
        m = re.search(r"[A-Z_]*(?:MEASURE|COUNT)\s*\(\s*([-+0-9.Ee]+)\s*\)", s) or re.search(rf"(?:INTEGER|REAL)_REPRESENTATION_ITEM\s*\((?:\s*{_S}\s*,)?\s*(?P<v>[-+0-9.Ee]+)\s*\)", s)
        if m:
            v = m.groupdict().get("v") or m[1]
            try: return f"{float(v):.10g}"
            except ValueError: return None
        m = re.search(rf"_MEASURE\s*\(\s*{_S}", s) or re.search(r"\.(T|F|TRUE|FALSE)\.", s)
        return decode(m[1]) if m else None
    name = {}
    for i, a in E["PRODUCT_DEFINITION"].items():
        r = re.findall(r"#(\d+)", a); f = E.get("PRODUCT_DEFINITION_FORMATION", {}).get(r[0] if r else "", ""); p = re.findall(r"#(\d+)", f); q = re.match(rf"\s*{_S}\s*,\s*{_S}", E.get("PRODUCT", {}).get(p[0] if p else "", ""))
        if q: name[i] = decode(q[2]).strip() or decode(q[1]).strip()
    per = {}
    for (k, d), r in link:
        for i in items.get(r, []):
            v = value(vals.get(i, ""))
            if v not in (None, ""):
                key = k or "속성"; per.setdefault(d, {}).setdefault(key, v)
    out, bad = {}, set()
    for i, n in name.items():
        a = per.get(i, {})
        if n in out and out[n] != a: bad.add(n)
        out.setdefault(n, a)
    return {n: a for n, a in out.items() if a and n not in bad}
