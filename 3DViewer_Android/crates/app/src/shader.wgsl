struct G { vp: mat4x4f, ldir: array<vec4f, 6>, lcol: array<vec4f, 6>, amb: vec4f, clip: array<vec4f, 3>, cfg: vec4u, size: vec4f, vdir: vec4f, bg0: vec4f, bg1: vec4f, hatch: vec4f };
struct O { m: mat4x4f, n0: vec4f, n1: vec4f, n2: vec4f, dif: vec4f, spc: vec4f, emi: vec4f, amb: vec4f, fl: vec4u };
@group(0) @binding(0) var<uniform> g: G;
@group(1) @binding(0) var<uniform> o: O;
@group(2) @binding(0) var tex: texture_2d<f32>;
@group(2) @binding(1) var smp: sampler;
const F_VCOL = 1u; const F_UNLIT = 4u; const F_NOCLIP = 8u; const F_SEL = 16u; const F_MIRROR = 32u; const F_WHITE = 64u; const F_ALLEDGE = 128u; const F_HOVER = 256u; const F_NOCAP = 512u;
struct V { @builtin(position) pos: vec4f, @location(0) w: vec3f, @location(1) n: vec3f, @location(2) c: vec4f, @location(3) uv: vec2f };
fn vtx(p: vec3f, n: vec4f, c: vec4f, uv: vec2f) -> V { var v: V; let w = o.m * vec4f(p, 1.0); v.w = w.xyz; v.pos = g.vp * vec4f(w.xyz, 1.0); v.n = o.n0.xyz * n.x + o.n1.xyz * n.y + o.n2.xyz * n.z;
  // 단면 채움(뒷면)이 맞닿은 옆 부품의 앞면과 겹치면 채움이 이기게 깊이만 조금 당긴다
  if (g.cfg.y != 0u && g.cfg.x > 0u && dot(v.n, todir(w.xyz)) < 0.0) { let q = g.vp * vec4f(mix(w.xyz, pull(w.xyz), 0.02), 1.0); v.pos.z = q.z / q.w * v.pos.w; }
  v.c = c; v.uv = uv; return v; }
@vertex fn vs(@location(0) p: vec3f, @location(1) n: vec4f, @location(2) c: vec4f) -> V { return vtx(p, n, c, vec2f(0.0)); }
@vertex fn vs_uv(@location(0) p: vec3f, @location(1) n: vec4f, @location(2) c: vec4f, @location(3) uv: vec2f) -> V { return vtx(p, n, c, uv); }
fn clipped(w: vec3f) -> bool { if ((o.fl.x & F_NOCLIP) != 0u) { return false; } for (var i = 0u; i < g.cfg.x; i++) { if (dot(g.clip[i].xyz, w) > g.clip[i].w) { return true; } } return false; }
fn todir(w: vec3f) -> vec3f { if (g.cfg.w != 0u) { return -g.vdir.xyz; } return normalize(-w); }
fn shade(w: vec3f, n0: vec3f, base: vec4f) -> vec3f {
  let e = todir(w); var n = normalize(n0); if (dot(n, e) < 0.0) { n = -n; }
  var c = o.emi.rgb + g.amb.rgb * max(base.rgb, o.amb.rgb);
  for (var i = 0; i < 6; i++) { let k = g.lcol[i].rgb; if (g.lcol[i].w > 0.0) { var l = g.ldir[i].xyz; if (g.ldir[i].w > 0.5) { l = normalize(l - w); } let d = max(dot(n, l), 0.0); c += k * base.rgb * d; if (d > 0.0 && o.spc.w > 0.0) { c += k * o.spc.rgb * pow(max(dot(n, normalize(l + e)), 0.0), o.spc.w); } } }
  return c; }
fn tint(c: vec3f) -> vec3f { if ((o.fl.x & F_SEL) != 0u) { return mix(c, vec3f(1.0, 0.55, 0.05), 0.55); } if ((o.fl.x & F_HOVER) != 0u) { return mix(c, vec3f(0.35, 0.75, 1.0), 0.3); } return c; }
fn frag(v: V, ff: bool, t: vec4f) -> vec4f {
  if (clipped(v.w)) { discard; }
  let front = ff != ((o.fl.x & F_MIRROR) != 0u);
  var b = o.dif * t; if ((o.fl.x & F_VCOL) != 0u) { b = vec4f(v.c.rgb * t.rgb, o.dif.a * v.c.a * t.a); }
  if ((o.fl.x & F_UNLIT) != 0u) { return vec4f(tint(b.rgb), b.a); }
  if (!front) { if (g.cfg.y != 0u && g.cfg.x > 0u && (o.fl.x & (F_NOCLIP | F_NOCAP)) == 0u) { let s = fract((v.pos.x + v.pos.y) / g.hatch.w); let h = select(1.0, 0.72, s < 0.14); return vec4f(tint(mix(b.rgb, g.hatch.rgb, 0.35) * h), 1.0); } if (g.cfg.z == 0u) { discard; } }
  if ((o.fl.x & F_WHITE) != 0u) { return vec4f(tint(vec3f(1.0)), b.a); }
  return vec4f(tint(clamp(shade(v.w, v.n, b), vec3f(0.0), vec3f(1.0))), b.a); }
@fragment fn fs(v: V, @builtin(front_facing) ff: bool) -> @location(0) vec4f { return frag(v, ff, vec4f(1.0)); }
@fragment fn fs_uv(v: V, @builtin(front_facing) ff: bool) -> @location(0) vec4f { let t = textureSample(tex, smp, vec2f(v.uv.x, 1.0 - v.uv.y)); return frag(v, ff, t); }
// ---- 선 ----
struct L { @builtin(position) pos: vec4f, @location(0) w: vec3f };
fn pull(w: vec3f) -> vec3f { if (g.cfg.w != 0u) { return w - g.vdir.xyz * g.vdir.w; } return w * 0.9988; }
fn line(k: u32, side: f32, p0: vec3f, p1: vec3f, n0: vec4f, n1: vec4f) -> L {
  var r: L; let a = (o.m * vec4f(p0, 1.0)).xyz; let b = (o.m * vec4f(p1, 1.0)).xyz; r.pos = vec4f(2.0, 2.0, 2.0, 1.0); r.w = a;
  if (n0.w < 0.5 && (o.fl.x & F_ALLEDGE) == 0u) { let e = todir((a + b) * 0.5); let x = o.n0.xyz * n0.x + o.n1.xyz * n0.y + o.n2.xyz * n0.z; let y = o.n0.xyz * n1.x + o.n1.xyz * n1.y + o.n2.xyz * n1.z; if (dot(x, e) * dot(y, e) > 0.0) { return r; } }
  let w = select(a, b, k == 1u); var c = g.vp * vec4f(pull(w), 1.0); r.w = w;
  if (side != 0.0) { let q0 = g.vp * vec4f(a, 1.0); let q1 = g.vp * vec4f(b, 1.0); if (q0.w > 0.0 && q1.w > 0.0) { var d = (q1.xy / q1.w - q0.xy / q0.w) * g.size.xy; let l = length(d); if (l > 1e-6) { d = d / l; } else { d = vec2f(1.0, 0.0); } c = vec4f(c.xy + vec2f(-d.y, d.x) * side * g.size.z / g.size.xy * c.w, c.z, c.w); } }
  r.pos = c; return r; }
@vertex fn vs_line(@builtin(vertex_index) i: u32, @location(0) p0: vec3f, @location(1) p1: vec3f, @location(2) n0: vec4f, @location(3) n1: vec4f) -> L { return line(i, 0.0, p0, p1, n0, n1); }
@vertex fn vs_quad(@builtin(vertex_index) i: u32, @location(0) p0: vec3f, @location(1) p1: vec3f, @location(2) n0: vec4f, @location(3) n1: vec4f) -> L { let k = select(0u, 1u, i == 1u || i == 2u || i == 4u); let s = select(-1.0, 1.0, i == 2u || i == 4u || i == 5u); return line(k, s, p0, p1, n0, n1); }
@fragment fn fs_line(v: L) -> @location(0) vec4f { if (clipped(v.w)) { discard; } return vec4f(tint(o.dif.rgb), o.dif.a); }
// ---- 점 ----
struct P { @builtin(position) pos: vec4f, @location(0) w: vec3f, @location(1) q: vec2f };
@vertex fn vs_pt(@builtin(vertex_index) i: u32, @location(0) p: vec3f) -> P { var r: P; let w = (o.m * vec4f(p, 1.0)).xyz; let q = vec2f(select(-1.0, 1.0, i == 1u || i == 2u || i == 4u), select(-1.0, 1.0, i == 2u || i == 4u || i == 5u)); let c = g.vp * vec4f(pull(w), 1.0); r.pos = vec4f(c.xy + q * g.size.w / g.size.xy * c.w, c.z, c.w); r.w = w; r.q = q; return r; }
@fragment fn fs_pt(v: P) -> @location(0) vec4f { if (clipped(v.w)) { discard; } if (o.fl.y != 0u) { if (min(abs(v.q.x), abs(v.q.y)) > 0.22) { discard; } } else if (dot(v.q, v.q) > 1.0) { discard; } return vec4f(tint(o.dif.rgb), 1.0); }
// ---- 배경, 옮겨 그리기 ----
struct B { @builtin(position) pos: vec4f, @location(0) uv: vec2f };
@vertex fn vs_full(@builtin(vertex_index) i: u32) -> B { var r: B; let p = vec2f(select(-1.0, 3.0, i == 1u), select(-1.0, 3.0, i == 2u)); r.pos = vec4f(p, 0.0, 1.0); r.uv = vec2f(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5); return r; }
@fragment fn fs_bg(v: B) -> @location(0) vec4f { let d = fract(sin(dot(v.pos.xy, vec2f(12.9898, 78.233))) * 43758.5453) - 0.5; return vec4f(mix(g.bg0.rgb, g.bg1.rgb, v.uv.y) + d / 255.0, g.bg0.a); }
@fragment fn fs_blit(v: B) -> @location(0) vec4f { return vec4f(textureSampleLevel(tex, smp, v.uv, 0.0).rgb, 1.0); }
@fragment fn fs_blit_srgb(v: B) -> @location(0) vec4f { let c = textureSampleLevel(tex, smp, v.uv, 0.0).rgb; return vec4f(select(pow((c + 0.055) / 1.055, vec3f(2.4)), c / 12.92, c <= vec3f(0.04045)), 1.0); }
