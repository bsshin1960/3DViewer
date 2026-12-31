//! 형식(U3D/PRC)에 관계없이 쓰는 공통 3D 장면.
use glam::{DMat4, DVec3, Vec2, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize)] pub struct Vert { pub p: u32, pub n: Vec3, pub c: [u8; 4], pub uv: Vec2 }
#[derive(Clone, Debug, Serialize, Deserialize)] pub struct Group { pub mat: usize, pub start: u32, pub end: u32 }
/// PRC의 정확한 원통·원 정보. 측정할 때 추정 대신 쓴다.
#[derive(Clone, Debug, Default, Serialize, Deserialize)] pub struct Exact { pub tri_surf: Vec<u32>, pub surfs: Vec<Surf> }
#[derive(Clone, Debug, Serialize, Deserialize)] pub enum Surf { Plane { o: DVec3, n: DVec3 }, Cyl { o: DVec3, d: DVec3, r: f64 }, Sphere { o: DVec3, r: f64 }, Cone { o: DVec3, d: DVec3, r: f64, half: f64 }, Torus { o: DVec3, d: DVec3, r1: f64, r2: f64 }, Other }
#[derive(Clone, Debug, Default, Serialize, Deserialize)] pub struct Mesh { pub name: String, pub pos: Vec<Vec3>, pub verts: Vec<Vert>, pub tris: Vec<[u32; 3]>, pub groups: Vec<Group>, pub lines: Vec<[u32; 2]>, pub line_col: Option<[f32; 4]>, pub points: Vec<u32>, pub has_color: bool, pub has_uv: bool, pub exact: Option<Exact>, pub bones: Vec<Bone>, pub weights: Vec<Vec<(u16, f32)>> }
#[derive(Clone, Debug, Serialize, Deserialize)] pub struct Bone { pub name: String, pub parent: Option<usize>, pub len: f32, pub disp: Vec3, pub rot: glam::Quat }
#[derive(Clone, Debug, Serialize, Deserialize)] pub struct Material { pub name: String, pub ambient: [f32; 3], pub diffuse: [f32; 3], pub specular: [f32; 3], pub emissive: [f32; 3], pub shininess: f32, pub opacity: f32, pub tex: Option<usize>, pub vertex_color: bool }
impl Default for Material { fn default() -> Self { Material { name: "기본".into(), ambient: [0.2; 3], diffuse: [0.75, 0.75, 0.78], specular: [0.2; 3], emissive: [0.; 3], shininess: 0.2, opacity: 1., tex: None, vertex_color: false } } }
#[derive(Clone, Debug, Serialize, Deserialize)] pub struct Texture { pub name: String, pub w: u32, pub h: u32, pub rgba: Vec<u8> }
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)] pub enum LightKind { Ambient, Dir, Point, Spot }
#[derive(Clone, Debug, Serialize, Deserialize)] pub struct Light { pub kind: LightKind, pub color: [f32; 3], pub intensity: f32, pub atten: [f32; 3], pub angle: f32, pub node: usize }
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)] pub enum NodeKind { Group, Model, Light, Camera, Pmi }
#[derive(Clone, Debug, Serialize, Deserialize)] pub struct Node { pub name: String, pub parent: Option<usize>, pub children: Vec<usize>, pub local: DMat4, pub kind: NodeKind, pub mesh: Option<usize>, /// 그룹별 재질 번호
    pub mats: Vec<usize>, pub visible: bool, pub meta: Vec<(String, String)>, pub motion: Option<Motion> }
#[derive(Clone, Debug, Serialize, Deserialize)] pub struct Motion { pub anim: usize, pub looped: bool, pub scale: f32, pub offset: f32 }
#[derive(Clone, Copy, Debug, Serialize, Deserialize)] pub struct Key { pub t: f32, pub disp: Vec3, pub rot: glam::Quat, pub scale: Vec3 }
#[derive(Clone, Debug, Default, Serialize, Deserialize)] pub struct Anim { pub name: String, pub tracks: Vec<(String, Vec<Key>)> }
#[derive(Clone, Debug, Serialize, Deserialize)] pub struct Camera { pub node: usize, pub fov: f64, pub ortho: Option<f64>, pub near: f32, pub far: f32 }
#[derive(Clone, Debug, Default, Serialize, Deserialize)] pub struct Scene { pub nodes: Vec<Node>, pub roots: Vec<usize>, pub meshes: Vec<Mesh>, pub materials: Vec<Material>, pub textures: Vec<Texture>, pub lights: Vec<Light>, pub cameras: Vec<Camera>, pub anims: Vec<Anim>, /// 단위 1이 몇 m인지
    pub unit_m: Option<f64>, pub warnings: Vec<String> }

impl Mesh {
    pub fn tri(&self, i: usize) -> [Vec3; 3] { let t = self.tris[i]; [0, 1, 2].map(|k| self.pos[self.verts[t[k] as usize].p as usize]) }
    pub fn tri_p(&self, i: usize) -> [u32; 3] { let t = self.tris[i]; [0, 1, 2].map(|k| self.verts[t[k] as usize].p) }
    pub fn bbox(&self) -> Option<(Vec3, Vec3)> { let mut it = self.pos.iter().filter(|p| p.is_finite()); let f = *it.next()?; Some(it.fold((f, f), |(a, b), p| (a.min(*p), b.max(*p)))) }
}
impl Scene {
    pub fn add_node(&mut self, name: &str, parent: Option<usize>, local: DMat4, kind: NodeKind) -> usize {
        let i = self.nodes.len(); self.nodes.push(Node { name: name.into(), parent, children: vec![], local, kind, mesh: None, mats: vec![], visible: true, meta: vec![], motion: None });
        match parent { Some(p) => self.nodes[p].children.push(i), None => self.roots.push(i) } i
    }
    pub fn world(&self, mut i: usize) -> DMat4 { let mut m = self.nodes[i].local; while let Some(p) = self.nodes[i].parent { m = self.nodes[p].local * m; i = p } m }
    /// 모든 노드의 월드 변환. `over`가 있으면 그 노드의 로컬 변환을 바꿔 쓴다. 부모 번호는 항상 자식보다 작다.
    pub fn worlds(&self, over: &std::collections::HashMap<usize, DMat4>) -> Vec<DMat4> { let mut w: Vec<DMat4> = Vec::with_capacity(self.nodes.len()); for (i, n) in self.nodes.iter().enumerate() { let l = over.get(&i).copied().unwrap_or(n.local); w.push(match n.parent { Some(p) => w[p] * l, None => l }) } w }
    pub fn tri_count(&self) -> usize { self.nodes.iter().filter_map(|n| n.mesh).map(|m| self.meshes[m].tris.len()).sum() }
    pub fn bounds(&self) -> Option<(DVec3, DVec3)> { let w = self.worlds(&Default::default()); let bb: Vec<_> = self.meshes.iter().map(|m| m.bbox()).collect(); let mut r: Option<(DVec3, DVec3)> = None;
        for (i, n) in self.nodes.iter().enumerate() { if let Some((a, b)) = n.mesh.and_then(|m| bb[m]) { let (a, b) = xf_box(&w[i], a, b); r = Some(match r { Some((c, d)) => (c.min(a), d.max(b)), None => (a, b) }) } } r }
}
pub fn xf_box(m: &DMat4, a: Vec3, b: Vec3) -> (DVec3, DVec3) { let (a, b) = (a.as_dvec3(), b.as_dvec3()); let mut r = (DVec3::INFINITY, DVec3::NEG_INFINITY); for i in 0..8 { let p = m.transform_point3(DVec3::new(if i & 1 == 0 { a.x } else { b.x }, if i & 2 == 0 { a.y } else { b.y }, if i & 4 == 0 { a.z } else { b.z })); r = (r.0.min(p), r.1.max(p)) } r }

/// 꼭짓점(위치·법선·색·좌표) 중복을 없애며 삼각형을 쌓는다.
pub struct MeshBuilder { pub m: Mesh, head: Vec<u32>, next: Vec<u32> }
impl MeshBuilder {
    pub fn new(name: &str, pos: Vec<Vec3>, cap: usize) -> Self { let n = pos.len(); MeshBuilder { m: Mesh { name: name.into(), pos, verts: Vec::with_capacity(cap.min(1 << 24)), ..Default::default() }, head: vec![u32::MAX; n], next: vec![] } }
    #[inline] pub fn vert(&mut self, v: Vert) -> u32 {
        let mut i = self.head[v.p as usize];
        while i != u32::MAX { let o = &self.m.verts[i as usize]; if o.c == v.c && o.uv == v.uv && (o.n - v.n).length_squared() < 1e-8 { return i } i = self.next[i as usize] }
        let k = self.m.verts.len() as u32; self.m.verts.push(v); self.next.push(self.head[v.p as usize]); self.head[v.p as usize] = k; k
    }
    /// 면을 재질별로 모아 그룹을 만든다.
    pub fn finish(mut self, tri_mat: Vec<u32>) -> Mesh {
        let n = tri_mat.iter().copied().max().map(|x| x as usize + 1).unwrap_or(1); let mut cnt = vec![0u32; n + 1]; for &t in &tri_mat { cnt[t as usize + 1] += 1 } for i in 0..n { cnt[i + 1] += cnt[i] }
        if n > 1 { let mut at = cnt.clone(); let mut o = vec![[0; 3]; self.m.tris.len()]; for (t, &g) in self.m.tris.iter().zip(&tri_mat) { o[at[g as usize] as usize] = *t; at[g as usize] += 1 }
            if let Some(e) = &mut self.m.exact { let mut at = cnt.clone(); let mut s = vec![0; e.tri_surf.len()]; for (t, &g) in e.tri_surf.iter().zip(&tri_mat) { s[at[g as usize] as usize] = *t; at[g as usize] += 1 } e.tri_surf = s } self.m.tris = o }
        self.m.groups = (0..n).filter(|&i| cnt[i + 1] > cnt[i]).map(|i| Group { mat: i, start: cnt[i], end: cnt[i + 1] }).collect(); self.m
    }
}
/// 법선이 없는 메시: 꺾인 각이 `deg`보다 작으면 이어서 매끄럽게 만든다.
pub fn smooth_normals(pos: &[Vec3], tris: &[[u32; 3]], deg: f32) -> Vec<[Vec3; 3]> {
    let fnorm: Vec<Vec3> = tris.iter().map(|t| { let [a, b, c] = t.map(|i| pos[i as usize]); (b - a).cross(c - a) }).collect(); let mut st = vec![0u32; pos.len() + 1]; for t in tris { for &i in t { st[i as usize + 1] += 1 } } for i in 0..pos.len() { st[i + 1] += st[i] }
    let mut at = st.clone(); let mut adj = vec![0u32; tris.len() * 3]; for (f, t) in tris.iter().enumerate() { for &i in t { adj[at[i as usize] as usize] = f as u32; at[i as usize] += 1 } } let c = deg.to_radians().cos();
    tris.iter().enumerate().map(|(f, t)| { let me = fnorm[f].normalize_or_zero(); t.map(|i| { let mut s = Vec3::ZERO; for &g in &adj[st[i as usize] as usize..st[i as usize + 1] as usize] { let q = fnorm[g as usize]; if q.normalize_or_zero().dot(me) >= c { s += q } } let s = s.normalize_or_zero(); if s == Vec3::ZERO { if me == Vec3::ZERO { Vec3::Z } else { me } } else { s } }) }).collect()
}
