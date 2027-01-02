//! 화면 배치: 도구 모음, 왼쪽 목록, 오른쪽 설정, 3D 위에 그리는 표시.
use eframe::egui::Key;
use crate::{app::*, extra, icons::{self, button, small}, platform as pf, state::*};
use eframe::egui::*;
use glam::{DMat4, DQuat, DVec3};
use v3d_core::{geom, measure::{Ent, Kind}, scene::*};

/// 가로 화면 메뉴의 높이
const MENU_H: f32 = 74.;
/// 낮은 화면에서 긴 메뉴를 밀어서 볼 수 있게 한다
fn tall<R>(ui: &mut Ui, on: bool, f: impl FnOnce(&mut Ui) -> R) -> R { if on { let h = (ui.ctx().content_rect().height() - MENU_H - 30.).max(150.); ScrollArea::vertical().max_height(h).show(ui, f).inner } else { f(ui) } }
fn c32(c: [f32; 3]) -> Color32 { Color32::from_rgb((c[0] * 255.) as u8, (c[1] * 255.) as u8, (c[2] * 255.) as u8) }
fn head(ui: &mut Ui, t: &str) { ui.add_space(4.); ui.label(RichText::new(t).strong().size(13.5)); }
fn hint(ui: &mut Ui, t: &str) { ui.label(RichText::new(t).weak().size(12.)); }
fn vec3_ui(ui: &mut Ui, v: &mut DVec3, sp: f64) -> bool { let mut c = false; ui.horizontal(|ui| for (k, x) in ["X", "Y", "Z"].iter().zip([&mut v.x, &mut v.y, &mut v.z]) { ui.label(*k); c |= ui.add(DragValue::new(x).speed(sp).max_decimals(4)).changed() }); c }
impl App {
    pub fn layout(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone(); let now = ctx.input(|i| i.time); let nar = ui.available_width() < 720.; let land = nar && ui.available_width() > ui.available_height() * 1.2; self.keys(&ctx, now);
        for f in ctx.input(|i| i.raw.dropped_files.clone()) { drop_file(f) }
        if self.extra.bare && self.m.is_some() { CentralPanel::default().frame(Frame::NONE).show(ui, |ui| self.viewport(ui)); let r = self.vrect; Area::new(Id::new("bare")).fixed_pos(r.left_top() + vec2(8., 8.)).show(&ctx, |ui| if small(ui, "x", "원래 화면으로 돌아가기").clicked() { self.bare(&ctx, false) }); self.dialogs(&ctx, now); return }
        let port_home = cfg!(target_os = "android") && self.m.is_none() && ui.available_width() <= ui.available_height();
        if port_home { CentralPanel::default().frame(Frame::NONE).show(ui, |ui| self.android_home(ui)); self.dialogs(&ctx, now); return }
        if self.shot.is_none() || self.extra.shot_ui { Panel::top("bar").resizable(false).show(ui, |ui| { ui.add_space(2.); self.toolbar(ui, nar, now); ui.add_space(2.) }); if !cfg!(target_os = "android") { Panel::bottom("status").resizable(false).show(ui, |ui| self.status(ui, nar)); } }
        if self.m.is_some() { let rs = self.side != Side::None; let ls = self.left && !(land && rs);
            if nar && !land { if ls || rs { let h = ui.available_height(); Panel::bottom("sheet").resizable(true).default_size(h * 0.42).size_range(120.0..=(h * 0.75).max(121.)).show(ui, |ui| if rs { self.side_ui(ui, now) } else { self.left_ui(ui, now) }); } }
            else { if ls { Panel::left("left").resizable(true).default_size(270.).size_range(200.0..=520.0).show(ui, |ui| self.left_ui(ui, now)); } if rs { Panel::right("right").resizable(true).default_size(if land { 270. } else { 300. }).size_range(260.0..=460.0).show(ui, |ui| self.side_ui(ui, now)); } }
            CentralPanel::default().frame(Frame::NONE).show(ui, |ui| self.viewport(ui));
            if cfg!(target_os = "android") && self.act != Act::None {
                let r = self.hud(); let v = ui.visuals().clone();
                let glass = Frame::NONE.fill(v.panel_fill.gamma_multiply(0.92)).corner_radius(8.).inner_margin(5.);
                Area::new(Id::new("mob_meas_bar")).fixed_pos(r.left_top() + vec2(8., 8.)).show(&ctx, |ui| glass.show(ui, |ui| ui.horizontal(|ui| {
                    if matches!(self.act, Act::Measure(Kind::Dist | Kind::Perp)) {
                        let lbl = if self.set.center { "원: 중심" } else { "원: 곡선" };
                        if ui.add(Button::new(RichText::new(lbl).strong()).min_size(vec2(84., 32.))).clicked() { self.set.center = !self.set.center }
                    } else if let Some(t) = self.act_text() { ui.label(RichText::new(t).strong()); }
                    if ui.add(Button::new("끝내기").min_size(vec2(60., 32.))).clicked() { self.act = Act::None; self.picks.clear(); if self.side == Side::Measure { self.side = Side::None } }
                })));
            }
        } else { CentralPanel::default().show(ui, |ui| self.welcome(ui)); }
        self.dialogs(&ctx, now) }
    /// 휴대폰 가로 화면: 3D를 화면 전체에 그리고 메뉴와 창은 그 위에 반투명하게 띄운다
    pub fn immersive(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone(); let now = ctx.input(|i| i.time); self.keys(&ctx, now); if ctx.input(|i| i.pointer.any_pressed()) { self.extra.imm.held = Popup::is_any_open(&ctx) } CentralPanel::default().frame(Frame::NONE).show(ui, |ui| self.viewport(ui)); let v = ui.visuals().clone();
        let glass = Frame::NONE.fill(v.panel_fill.gamma_multiply(0.88)).corner_radius(8.).inner_margin(6.); if self.act != Act::None { self.extra.imm.menu = false } let r = self.hud();
        if let Some(t) = self.act_text() { Area::new(Id::new("imm_act")).fixed_pos(r.left_top() + vec2(8., 8.)).show(&ctx, |ui| glass.show(ui, |ui| ui.horizontal(|ui| { ui.label(RichText::new(t).strong()); if matches!(self.act, Act::Measure(Kind::Dist | Kind::Perp)) { let lbl = if self.set.center { "원: 중심" } else { "원: 곡선" }; if ui.add(Button::new(RichText::new(lbl).strong()).min_size(vec2(84., 34.))).clicked() { self.set.center = !self.set.center } } if ui.add(Button::new("끝내기").min_size(vec2(64., 34.))).clicked() { if matches!(self.act, Act::Measure(_)) && self.side == Side::Measure { self.side = Side::None } self.act = Act::None; self.picks.clear() } }))); }
        if self.side != Side::None { self.left = false } if self.side != Side::None || self.left { let w = 300f32.min(r.width() * 0.5); Area::new(Id::new("imm_side")).fixed_pos(pos2(r.right() - w - 8., r.top() + 8.)).show(&ctx, |ui| glass.show(ui, |ui| { ui.set_width(w - 12.); ui.set_height(r.height() - 28.); if self.side != Side::None { self.side_ui(ui, now) } else { self.left_ui(ui, now) } })); }
        if self.extra.imm.menu { icons::HIT.with(|h| h.set(false)); icons::BIG.with(|b| b.set(true)); Area::new(Id::new("imm_menu")).fixed_pos(pos2(r.left() + 8., r.bottom() + 2.)).show(&ctx, |ui| glass.show(ui, |ui| { ui.set_width(r.width() - 28.); self.toolbar(ui, true, now) })); icons::BIG.with(|b| b.set(false));
            let pop = Popup::is_any_open(&ctx); let hit = icons::HIT.with(|h| h.get()); let on = ctx.input(|i| if i.pointer.any_down() { i.pointer.interact_pos() } else { None }).and_then(|p| ctx.layer_id_at(p)).is_some_and(|l| l.order != Order::Background);
            if pop || on { self.extra.imm.at = now } let left = 4. - (now - self.extra.imm.at); if !pop && (hit || self.extra.imm.pop || left <= 0.) { self.extra.imm.menu = false; ctx.request_repaint() } else { ctx.request_repaint_after(std::time::Duration::from_secs_f64(left.max(0.05))) } self.extra.imm.pop = pop }
        else { self.extra.imm.pop = false }
        self.dialogs(&ctx, now) }
    /// 가로 화면 누르기: 두 번 연속 누르면 메뉴를 켜고, 한 번 누르면 떠 있는 메뉴와 선택을 끈다. 작은 메뉴를 닫는 누르기는 세지 않는다
    pub fn imm_tap(&mut self, ctx: &Context, p: Pos2, now: f64) { let last = self.extra.imm.last.take(); if self.extra.imm.held || Popup::is_any_open(ctx) { return } if self.extra.imm.menu { self.extra.imm.at = now; if !self.cube_click(p, now) { self.extra.imm.menu = false; self.sel.clear() } } else if last.is_some_and(|(t, q)| now - t < 0.45 && q.distance(p) < 50.) { self.extra.imm.at = now; self.extra.imm.menu = true } else { self.extra.imm.last = Some((now, p)); self.sel.clear() } }
    pub fn bare(&mut self, ctx: &Context, on: bool) { self.extra.bare = on; #[cfg(not(any(target_arch = "wasm32", target_os = "android")))] { ctx.send_viewport_cmd(ViewportCommand::WindowLevel(if on { WindowLevel::AlwaysOnTop } else { WindowLevel::Normal })); if on { ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(560., 420.))) } else { ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(1280., 800.))) } } let _ = ctx; }
    fn keys(&mut self, ctx: &Context, now: f64) { let hk = |m, k| ctx.input_mut(|i| i.consume_key(m, k)); #[cfg(target_os = "android")] if hk(Modifiers::NONE, Key::BrowserBack) { if Popup::is_any_open(ctx) { Popup::close_all(ctx) } else if self.dialog.is_some() { self.dialog = None } else if self.act != Act::None { if self.extra.imm.on && matches!(self.act, Act::Measure(_)) && self.side == Side::Measure { self.side = Side::None } self.act = Act::None; self.picks.clear() } else if self.extra.bare && !self.extra.imm.on { self.bare(ctx, false) } else if self.side != Side::None { self.side = Side::None } else if self.left && self.m.is_some() { self.left = false } else if self.extra.imm.menu { self.extra.imm.menu = false } else if self.m.is_some() { self.m = None; self.models.clear(); self.name.clear(); self.path = None; self.fail = None; self.side = Side::None; self.left = false; } else if !self.extra.home.sel.is_empty() { self.extra.home.sel.clear(); self.extra.home.last_sel = None; } else if self.extra.home.folder.is_some() { self.extra.home.folder = None } else if self.extra.home.searching { self.extra.home.searching = false; self.extra.home.query.clear() } else { pf::back() } } let c = Modifiers::COMMAND; if hk(c, Key::O) { pf::open("pdf") } if hk(c, Key::S) { self.save_work() } if ctx.memory(|m| m.focused().is_some()) { return } if hk(c | Modifiers::SHIFT, Key::Z) || hk(c, Key::Y) { self.do_undo(true) } if hk(c, Key::Z) { self.do_undo(false) } if self.m.is_none() { return }
        if hk(Modifiers::NONE, Key::Escape) { if self.act != Act::None { self.act = Act::None; self.picks.clear() } else if self.extra.bare { self.bare(ctx, false) } else { self.sel.clear() } } if hk(Modifiers::NONE, Key::F) { self.fit(true, now) } if hk(Modifiers::NONE, Key::H) { self.hide_sel() } if hk(Modifiers::NONE, Key::I) { self.isolate() } if hk(Modifiers::SHIFT, Key::H) { self.show_all() } if hk(Modifiers::NONE, Key::Home) { self.home(now) } if hk(Modifiers::NONE, Key::PageUp) { self.step_view(-1, now) } if hk(Modifiers::NONE, Key::PageDown) { self.step_view(1, now) } if hk(Modifiers::NONE, Key::P) { self.st.cam.ortho = !self.st.cam.ortho } if hk(Modifiers::NONE, Key::M) { self.act = Act::Measure(Kind::Dist); self.side = Side::Measure } if hk(Modifiers::NONE, Key::C) { self.toggle_cut() } if hk(Modifiers::NONE, Key::F11) { self.full(ctx) } if hk(Modifiers::NONE, Key::Space) && self.anim_len() > 0. { self.playing = !self.playing } }
    pub fn anim_len(&self) -> f64 { self.m.as_ref().map(|m| m.anim_len).unwrap_or(0.) }
    fn full(&mut self, ctx: &Context) { #[cfg(target_arch = "wasm32")] { let _ = ctx; pf::fullscreen() } #[cfg(target_os = "android")] { let _ = ctx; self.extra.bare = !self.extra.bare } #[cfg(not(any(target_arch = "wasm32", target_os = "android")))] { let f = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false)); ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!f)) } }
    pub fn save_work(&mut self) { if self.m.is_some() { let n = format!("{}.3dview", self.name); let d = serde_json::to_vec(&self.sess()).unwrap_or_default(); pf::save(&n, "application/json", d) } }
    pub fn toggle_cut(&mut self) { if self.st.cuts.iter().any(|c| c.on) { for c in &mut self.st.cuts { c.on = false } if self.side == Side::Section { self.side = Side::None } } else { if self.st.cuts.is_empty() { let p = self.m.as_ref().unwrap().prep.center(); self.st.cuts.push(Cut::new(DVec3::X, p)) } else { for c in &mut self.st.cuts { c.on = true } } self.side = Side::Section } }
    fn set_side(&mut self, s: Side) { self.side = if self.side == s { Side::None } else { s } }
    fn light_bg(&mut self, ui: &mut Ui, tx: bool) { let imm = self.extra.imm.on; let r = button(ui, "light", "조명", "조명 바꾸기", false, tx); Popup::menu(&r).show(|ui| tall(ui, imm, |ui| for l in Lights::ALL { if ui.selectable_label(self.st.light == *l, l.ko()).clicked() { self.st.light = *l; ui.close() } }));
                    let r = button(ui, "bg", "배경", "배경색", false, tx); Popup::menu(&r).close_behavior(PopupCloseBehavior::CloseOnClickOutside).show(|ui| self.bg_ui(ui)); }
    fn toolbar(&mut self, ui: &mut Ui, nar: bool, now: f64) { let tx = self.set.icon_text; let has = self.m.is_some(); let imm = self.extra.imm.on; let full = self.set.full || imm; let ctx = ui.ctx().clone();
        ScrollArea::horizontal().auto_shrink([false, true]).show(ui, |ui| ui.horizontal(|ui| { ui.spacing_mut().item_spacing.x = 2.;
            if button(ui, "open", "열기", "3D 파일 열기 (Ctrl+O)", false, tx).clicked() { pf::open("pdf") }
            ui.add_enabled_ui(has, |ui| {
                if button(ui, "tree", "목록", "부품·뷰·측정 목록", self.left, tx).clicked() { self.left = !self.left; if nar { self.side = Side::None } } ui.separator();
                if button(ui, "home", "기본 뷰", "기본 보기로 돌아가기 (Home)", false, tx).clicked() { self.home(now) }
                if self.views.len() > 1 { if button(ui, "prev", "이전", "이전 뷰 (Page Up)", false, tx).clicked() { self.step_view(-1, now) } if button(ui, "next", "다음", "다음 뷰 (Page Down)", false, tx).clicked() { self.step_view(1, now) } }
                if button(ui, "fit", "맞추기", "보이는 부품 전체를 화면에 맞추기", false, tx).clicked() { self.fit(false, now) } ui.separator();
                let tools = [(Tool::Orbit, "orbit", "회전", "끌어서 상하·좌우 회전"), (Tool::Spin, "spin", "좌우 회전", "위쪽 축을 세운 채 회전"), (Tool::Pan, "pan", "이동", "끌어서 이동 (오른쪽 단추 또는 Shift)"), (Tool::Zoom, "zoom", "확대", "위아래로 끌어 확대·축소 (휠도 가능)"), (Tool::Walk, "walk", "걷기", "누른 채 끄는 쪽으로 이동 (W·A·S·D)"), (Tool::Fly, "fly", "날기", "보는 방향으로 날아가기 (W·A·S·D·Q·E)")];
                if full && !nar { for (t, i, l, h) in tools { if button(ui, i, l, h, self.tool == t, tx).clicked() { self.tool = t } } } else { let c = tools.iter().find(|t| t.0 == self.tool).unwrap(); let r = button(ui, c.1, c.2, "움직이는 방법 고르기", false, tx); Popup::menu(&r).show(|ui| tall(ui, imm, |ui| for (t, _, l, h) in tools { if ui.selectable_label(self.tool == t, format!("{l} — {h}")).clicked() { self.tool = t; ui.close() } })); } ui.separator();
                let o = self.st.cam.ortho; if button(ui, if o { "ortho" } else { "persp" }, if o { "직교" } else { "원근" }, "직교·원근 투영 바꾸기 (P)", false, tx).clicked() { self.st.cam.ortho = !o }
                let r = button(ui, "mode", "표시", "렌더링 모드", false, tx); Popup::menu(&r).show(|ui| tall(ui, imm, |ui| for m in Mode::ALL { if ui.selectable_label(self.st.mode == *m, m.ko()).clicked() { self.st.mode = *m; ui.close() } }));
                let r = button(ui, "eye", "뷰", "저장된 뷰로 전환", false, tx); Popup::menu(&r).show(|ui| tall(ui, imm, |ui| { for i in 0..self.views.len() { let nm = self.views[i].name.clone(); if ui.selectable_label(self.cur_view == Some(i), nm).clicked() { self.apply_view(i, now); ui.close() } } ui.separator(); if ui.button("현재 화면 저장").clicked() { let n = (1..).map(|i| format!("새 뷰 {i}")).find(|n| self.views.iter().all(|v| &v.name != n)).unwrap(); self.views.push(SView { name: n.clone(), st: self.keep_st(), from_pdf: false }); self.cur_view = Some(self.views.len() - 1); self.tab = Tab::Views; self.left = true; self.rename = Some((self.views.len() - 1, n)); ui.close() } }));
                if full && !imm { self.light_bg(ui, tx) } ui.separator();
                if button(ui, "section", "단면", "단면 보기 (C)", self.st.cuts.iter().any(|c| c.on), tx).clicked() { if self.side == Side::Section || !self.st.cuts.iter().any(|c| c.on) { self.toggle_cut() } else { self.side = Side::Section } }
                if button(ui, "measure", "측정", "거리·각도·반지름 측정 (M)", matches!(self.act, Act::Measure(_)), tx).clicked() { if matches!(self.act, Act::Measure(_)) { self.act = Act::None; self.side = Side::None } else { self.act = Act::Measure(Kind::Dist); self.side = Side::Measure } self.picks.clear() }
                if button(ui, "note", "주석", "모델을 눌러 주석 달기", self.act == Act::Note, tx).clicked() { self.act = if self.act == Act::Note { Act::None } else { Act::Note } }
                if full { if button(ui, "explode", "분해", "조립체 벌려 보기", self.st.explode > 0., tx).clicked() { self.set_side(Side::Explode) } if button(ui, "camera", "카메라", "카메라 속성", self.side == Side::Camera, tx).clicked() { self.set_side(Side::Camera) } ui.separator(); if button(ui, "compare", "비교", "다른 모델과 비교", self.side == Side::Compare, tx).clicked() { self.set_side(Side::Compare) } if button(ui, "clash", "간섭", "겹친 부품 찾기", self.side == Side::Clash, tx).clicked() { self.set_side(Side::Clash) } } if imm { self.light_bg(ui, tx) } ui.separator();
                if button(ui, "export", "내보내기", "그림·웹 파일·보고서·3D 형식으로 저장", self.side == Side::Export, tx).clicked() { self.set_side(Side::Export) }
                if button(ui, "save", "작업 저장", "뷰·측정·주석을 파일로 저장 (Ctrl+S)", false, tx).clicked() { self.save_work() } ui.add_enabled_ui(!self.undo.is_empty(), |ui| if button(ui, "undo", "취소", "실행 취소 (Ctrl+Z)", false, tx).clicked() { self.do_undo(false) }); ui.add_enabled_ui(!self.redo.is_empty(), |ui| if button(ui, "redo", "다시", "다시 실행 (Ctrl+Y)", false, tx).clicked() { self.do_undo(true) }); });
            ui.separator(); let r = button(ui, "more", "더 보기", "그 밖의 기능", false, tx); Popup::menu(&r).show(|ui| tall(ui, imm, |ui| self.more_menu(ui, &ctx, has))); })); }
    fn more_menu(&mut self, ui: &mut Ui, ctx: &Context, has: bool) { ui.set_min_width(190.); let imm = self.extra.imm.on; let mut f = self.set.full; if !imm && ui.checkbox(&mut f, "모든 도구 보이기 (전체 화면 구성)").changed() { self.set.full = f }
        ui.add_enabled_ui(has, |ui| { if cfg!(target_os = "android") { if ui.button("작업 저장").clicked() { self.save_work() } if ui.button("내보내기 (그림·보고서·3D)").clicked() { self.side = Side::Export } } if ui.button("저장한 작업 불러오기").clicked() { pf::open("3dview") } if !imm && ui.button(key("전체 화면 (F11)")).clicked() { self.full(ctx) } if !cfg!(target_os = "android") && ui.button("떠 있는 작은 창").clicked() { #[cfg(target_arch = "wasm32")] pf::float(); #[cfg(not(target_arch = "wasm32"))] self.bare(ctx, true) }
            if !cfg!(target_os = "android") && !cfg!(target_arch = "wasm32") { if ui.button("Acrobat으로 열기").clicked() { let p = self.path.clone().unwrap_or_default(); if !pf::open_acrobat(&p) { let t = ctx.input(|i| i.time); self.say("이 PC에서 Acrobat을 찾지 못했습니다.", true, t) } } if ui.button("웹브라우저로 보기").clicked() { extra::open_in_web(self) } }
            if self.models.get(self.cur).map(|m| m.script.is_some()).unwrap_or(false) && ui.button("PDF의 JavaScript").clicked() { self.side = Side::Script } }); ui.separator(); if ui.button("설정").clicked() { self.side = Side::Settings; if !has { self.dialog = Some(Dlg::Text("설정".into(), String::new())) } } if ui.button("사용 방법").clicked() { self.dialog = Some(Dlg::Text("사용 방법".into(), HELP.into())) } if ui.button("프로그램 정보").clicked() { self.dialog = Some(Dlg::About) } }
    fn bg_ui(&mut self, ui: &mut Ui) { ui.horizontal(|ui| for c in [[1.; 3], [0.93, 0.95, 0.97], [0.6, 0.65, 0.72], [0.2, 0.23, 0.28], [0.; 3], [0.1, 0.2, 0.4]] { let (r, q) = ui.allocate_exact_size(vec2(26., 26.), Sense::click()); ui.painter().rect(r, 4., c32(c), Stroke::new(if self.st.bg == c { 2.5 } else { 1. }, if self.st.bg == c { Color32::from_rgb(30, 110, 220) } else { Color32::GRAY }), StrokeKind::Inside); if q.clicked() { self.st.bg = c } }); ui.horizontal(|ui| { ui.color_edit_button_rgb(&mut self.st.bg); ui.label("다른 색"); ui.checkbox(&mut self.st.grad, "그러데이션") }); }
    fn act_text(&self) -> Option<&'static str> { match &self.act { Act::None => None, Act::Measure(Kind::Radius) => Some("둥근 모서리나 원통을 누르세요"), Act::Measure(Kind::Perp) => Some(if self.picks.is_empty() { "기준 모서리나 면을 누르세요" } else { "잴 점을 누르세요" }), Act::Measure(_) => Some(if self.picks.is_empty() { if cfg!(target_os = "android") { "첫 번째 위치를 누르세요" } else { "첫 번째 위치를 누르세요 (Ctrl: 스냅 끄기)" } } else { if cfg!(target_os = "android") { "두 번째 위치를 누르세요 (뒤로 가기: 취소)" } else { "두 번째 위치를 누르세요 (Esc: 취소)" } }), Act::Note => Some("주석을 달 곳을 누르세요"), Act::CutFace(_) => Some("절단면을 맞출 면을 누르세요"), Act::Cut3(_, v) => Some(["첫 번째 점을 누르세요", "두 번째 점을 누르세요", "세 번째 점을 누르세요"][v.len().min(2)]), Act::CamTarget => Some("카메라가 바라볼 곳을 누르세요"), Act::CamFace => Some("정면으로 볼 면을 누르세요") } }
    fn status(&mut self, ui: &mut Ui, nar: bool) { ui.horizontal(|ui| { if let Some(m) = &self.m { let n = self.sel_items().len(); let act = self.act_text(); if let Some(a) = act { ui.label(RichText::new(a).strong().color(ui.visuals().selection.stroke.color)); } else if !nar { ui.label(&self.name); } let t = m.scene.tri_count(); let known = m.unit_m.is_some(); if n > 0 { ui.label(format!("선택 {n}개")); }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| { if !nar { ui.label(format!("{} · {}", pf::NAME, if self.lod_on && self.moving > 0. { "간략 표시 중" } else { self.st.mode.ko() })); ui.separator(); } ui.label(format!("삼각형 {}", comma(t))); ui.separator(); let u = if known { "" } else { " (단위 확인 필요)" }; if ui.add(Label::new(format!("단위 {}{u}", self.unit().1)).sense(Sense::click())).on_hover_text("눌러서 단위·축척 설정").clicked() { self.dialog = Some(Dlg::Unit) } }); } else { ui.label(match &self.busy { Some(b) => b.0.as_str(), None => "파일을 열어 주세요" }); } }); }
    #[cfg(target_os = "android")]
    fn android_home(&mut self, ui: &mut Ui) {
        if !self.extra.home.loaded {
            self.extra.home.loaded = true;
            self.extra.home.favs = pf::favs_load().into_iter().collect();
            self.extra.home.recent = pf::recent_load();
            pf::scan();
        }
        let scan = pf::SCAN.lock().unwrap().clone();
        let rect = ui.available_rect_before_wrap();
        ui.painter().rect_filled(rect, 0., Color32::from_rgb(18, 20, 24));
        let hdr = Color32::from_rgb(30, 128, 62);
        let tabs = ["전체", "STP", "STL", "PDF", "GLB", "OBJ", "U3D"];
        let nav_h = 48.0;

        // 1. 상단 녹색 헤더 + 7개 탭 균등 배치
        Frame::NONE.fill(hdr).show(ui, |ui| {
            ui.set_width(rect.width());
            ui.add_space(6.);
            ui.horizontal(|ui| {
                ui.add_space(12.);
                if self.extra.home.searching {
                    let w = (rect.width() - 68.).max(120.);
                    field(ui, "hfind", &mut self.extra.home.query, "파일 이름 검색", 1, w);
                    if ui.add(Button::new(RichText::new("×").size(18.).color(Color32::WHITE)).frame(false).min_size(vec2(34., 34.))).clicked() {
                        self.extra.home.searching = false; self.extra.home.query.clear();
                    }
                } else {
                    ui.label(RichText::new("3D 뷰어").size(20.).strong().color(Color32::WHITE));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(8.);
                        let (r_ref, q_ref) = ui.allocate_exact_size(vec2(36., 36.), Sense::click());
                        icons::draw(ui.painter(), r_ref.shrink(7.), "redo", Color32::WHITE);
                        if q_ref.clicked() { pf::scan() }
                        let (r_src, q_src) = ui.allocate_exact_size(vec2(36., 36.), Sense::click());
                        icons::draw(ui.painter(), r_src.shrink(7.), "zoom", Color32::WHITE);
                        if q_src.clicked() { self.extra.home.searching = true }
                    });
                }
            });
            ui.add_space(4.);
            // 7개 카테고리 탭 수평 균등 배치
            let cell = rect.width() / tabs.len() as f32;
            let (tr, _) = ui.allocate_exact_size(vec2(rect.width(), 36.), Sense::hover());
            for (i, &t) in tabs.iter().enumerate() {
                let cr = Rect::from_min_size(pos2(tr.left() + cell * i as f32, tr.top()), vec2(cell, 36.));
                let resp = ui.interact(cr, ui.id().with(("htab", i)), Sense::click());
                let act = self.extra.home.ext_tab == i;
                let col = if act { Color32::WHITE } else { Color32::from_rgb(205, 238, 215) };
                ui.painter().text(cr.center() - vec2(0., 2.), Align2::CENTER_CENTER, t, FontId::proportional(13.5), col);
                if act {
                    ui.painter().rect_filled(Rect::from_min_max(pos2(cr.left() + 6., cr.bottom() - 3.5), pos2(cr.right() - 6., cr.bottom())), 1.5, Color32::WHITE);
                }
                if resp.clicked() { self.extra.home.ext_tab = i; }
            }
        });

        // 2. 중앙 본문 (남은 높이 - 하단 네비게이션 바)
        let body_h = (ui.available_height() - nav_h).max(100.);
        ui.allocate_ui_with_layout(vec2(rect.width(), body_h), Layout::top_down(Align::Min), |ui| {
            if let Some((t, _)) = self.busy.clone() {
                ui.vertical_centered(|ui| { ui.add_space(body_h * 0.32); ui.add(Spinner::new().size(40.)); ui.add_space(10.); ui.label(RichText::new(t).size(15.).color(Color32::WHITE)); });
                return;
            }
            if let Some(t) = self.fail.clone() {
                Frame::NONE.fill(Color32::from_rgb(90, 28, 28)).corner_radius(8.).inner_margin(10.).outer_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
                    ui.set_width(rect.width() - 44.);
                    ui.label(RichText::new(t).size(13.).color(Color32::WHITE));
                });
            }
            if scan.started && !scan.loading && !scan.perm {
                ui.vertical_centered(|ui| {
                    ui.add_space(body_h * 0.22);
                    Frame::NONE.fill(Color32::from_rgb(30, 33, 39)).stroke(Stroke::new(1., Color32::from_rgb(52, 58, 68))).corner_radius(14.).inner_margin(20.).show(ui, |ui| {
                        ui.set_width((rect.width() - 64.).min(340.));
                        ui.vertical_centered(|ui| {
                            ui.label(RichText::new("3D 파일 자동 찾기").size(18.).strong().color(Color32::WHITE));
                            ui.add_space(8.);
                            ui.label(RichText::new("휴대폰에 저장된 STP, STL, 3DPDF, GLB, OBJ, U3D 파일을\n자동으로 불러오려면 파일 접근 권한이 필요합니다.").size(13.5).color(Color32::from_rgb(185, 194, 208)));
                            ui.add_space(16.);
                            if ui.add(Button::new(RichText::new("파일 접근 권한 허용").size(15.).strong().color(Color32::WHITE)).fill(hdr).min_size(vec2(220., 44.))).clicked() { pf::req_perm() }
                            ui.add_space(8.);
                            if ui.add(Button::new(RichText::new("권한 없이 직접 열기").size(14.)).min_size(vec2(220., 38.))).clicked() { pf::open("pdf") }
                        });
                    });
                });
                return;
            }
            if scan.loading && scan.items.is_empty() {
                ui.vertical_centered(|ui| { ui.add_space(body_h * 0.32); ui.add(Spinner::new().size(36.)); ui.add_space(10.); ui.label(RichText::new("3D 파일을 찾는 중...").size(14.5).color(Color32::from_rgb(200, 208, 220))); });
                return;
            }

            let match_ext = |ext: &str, tab: usize| -> bool {
                match tab { 0 => true, 1 => ext == "STP", 2 => ext == "STL", 3 => ext == "3DPDF", 4 => ext == "GLB", 5 => ext == "OBJ", 6 => ext == "U3D" || ext == "PRC", _ => true }
            };
            let q = self.extra.home.query.trim().to_lowercase();

            // 파일 목록 필터링 (nav_tab: 0=홈, 1=즐겨찾기)
            let mut list: Vec<pf::ScanItem> = scan.items.clone();
            list.retain(|it| {
                if !match_ext(&it.ext, self.extra.home.ext_tab) { return false }
                if self.extra.home.nav_tab == 1 && !self.extra.home.favs.contains(&it.path) { return false }
                if !q.is_empty() && !it.name.to_lowercase().contains(&q) { return false }
                true
            });

            let mut open_path: Option<String> = None;
            let mut toggle_fav: Option<String> = None;
            let now = ui.input(|i| i.time);
            let ppos = ui.input(|i| i.pointer.interact_pos());
            let pdown = ui.input(|i| i.pointer.primary_down());
            let was_fired = self.extra.home.press.map(|x| x.3).unwrap_or(false);
            if !pdown { self.extra.home.press = None; }
            let mut long_hit: Option<usize> = None;
            let mut click_sel: Option<usize> = None;
            let sel_mode = !self.extra.home.sel.is_empty();
            ScrollArea::vertical().id_salt("h_files").auto_shrink([false, false]).show(ui, |ui| {
                ui.add_space(8.);
                if list.is_empty() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(70.);
                        let msg = if self.extra.home.nav_tab == 1 { "즐겨찾기한 파일이 없습니다." } else { "해당 형식의 3D 파일이 없습니다." };
                        ui.label(RichText::new(msg).size(14.5).color(Color32::from_rgb(150, 158, 170)));
                    });
                }
                for (idx, it) in list.iter().enumerate() {
                    let (slot, _) = ui.allocate_exact_size(vec2(rect.width(), 74.), Sense::hover());
                    let cr = Rect::from_min_max(pos2(slot.left() + 12., slot.top() + 3.), pos2(slot.right() - 12., slot.bottom() - 3.));
                    let star_r = Rect::from_min_max(pos2(cr.right() - 48., cr.top()), cr.max);
                    let card_r = Rect::from_min_max(cr.min, pos2(cr.right() - 48., cr.bottom()));
                    let q_card = ui.interact(card_r, ui.id().with(("hc", idx)), Sense::click());
                    let q_star = ui.interact(star_r, ui.id().with(("hs", idx)), Sense::click());

                    // 길게 누르기(0.45초) 감지: ScrollArea 안에서도 터치 좌표를 직접 추적해 확실히 감지
                    if pdown {
                        if let Some(pp) = ppos {
                            if card_r.contains(pp) {
                                match self.extra.home.press {
                                    Some((pi, t0, p0, fired)) if pi == idx => {
                                        if pp.distance(p0) > 18. { self.extra.home.press = None; }
                                        else if !fired && now - t0 >= 0.45 {
                                            self.extra.home.press = Some((pi, t0, p0, true));
                                            long_hit = Some(idx);
                                        } else if !fired { ui.ctx().request_repaint_after(std::time::Duration::from_millis(50)); }
                                    }
                                    None => {
                                        self.extra.home.press = Some((idx, now, pp, false));
                                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }

                    let is_sel = self.extra.home.sel.contains(&it.path);
                    let bg = if is_sel { Color32::from_rgb(28, 48, 74) } else if q_card.is_pointer_button_down_on() { Color32::from_rgb(42, 46, 54) } else { Color32::from_rgb(30, 33, 39) };
                    let bd = if is_sel { Stroke::new(1.8, Color32::from_rgb(56, 189, 248)) } else { Stroke::new(1., Color32::from_rgb(48, 52, 60)) };
                    ui.painter().rect(cr, 12., bg, bd, StrokeKind::Inside);

                    // 확장자 배지
                    let bcol = match it.ext.as_str() {
                        "STP" => Color32::from_rgb(36, 115, 220),
                        "STL" => Color32::from_rgb(225, 120, 30),
                        "3DPDF" => Color32::from_rgb(205, 48, 48),
                        "GLB" => Color32::from_rgb(130, 75, 210),
                        "OBJ" => Color32::from_rgb(25, 155, 150),
                        _ => Color32::from_rgb(42, 158, 78),
                    };
                    let br = Rect::from_min_size(cr.left_top() + vec2(12., 11.), vec2(46., 46.));
                    ui.painter().rect_filled(br, 7., bcol);
                    ui.painter().add(Shape::convex_polygon(vec![pos2(br.right() - 11., br.top()), br.right_top(), pos2(br.right(), br.top() + 11.)], bg, Stroke::NONE));
                    let fsz = if it.ext.len() >= 5 { 10.5 } else { 12. };
                    ui.painter().text(br.center() + vec2(0., 3.), Align2::CENTER_CENTER, &it.ext, FontId::proportional(fsz), Color32::WHITE);

                    // 파일명 & 수정일·용량
                    let max_tw = (card_r.width() - 74.).max(80.);
                    let g = ui.painter().layout_no_wrap(it.name.clone(), FontId::proportional(14.5), Color32::from_rgb(240, 244, 248));
                    let clip_p = ui.painter().with_clip_rect(Rect::from_min_size(cr.left_top() + vec2(68., 10.), vec2(max_tw, 24.)));
                    clip_p.galley(cr.left_top() + vec2(68., 13.), g, Color32::from_rgb(240, 244, 248));
                    let meta = format!("{} · {}", fmt_time(it.mtime), fmt_size(it.size));
                    ui.painter().text(cr.left_top() + vec2(68., 44.), Align2::LEFT_CENTER, meta, FontId::proportional(12.), Color32::from_rgb(148, 156, 168));

                    // 즐겨찾기 5각 별표 (선택 모드일 때는 선택 체크 원 표시)
                    if sel_mode {
                        let sc = star_r.center();
                        if is_sel {
                            ui.painter().circle_filled(sc, 11., Color32::from_rgb(56, 189, 248));
                            ui.painter().line_segment([sc + vec2(-5., 0.), sc + vec2(-1., 4.)], Stroke::new(2.2, Color32::WHITE));
                            ui.painter().line_segment([sc + vec2(-1., 4.), sc + vec2(5., -4.)], Stroke::new(2.2, Color32::WHITE));
                        } else {
                            ui.painter().circle_stroke(sc, 10., Stroke::new(1.8, Color32::from_rgb(130, 140, 155)));
                        }
                        if !was_fired && (q_star.clicked() || q_card.clicked()) { click_sel = Some(idx); }
                    } else {
                        let fav = self.extra.home.favs.contains(&it.path);
                        draw_star(ui.painter(), star_r.center(), 10.5, fav);
                        if q_star.clicked() { toggle_fav = Some(it.path.clone()); }
                        else if !was_fired && q_card.clicked() { open_path = Some(it.path.clone()); }
                    }
                }
                ui.add_space(8.);
            });

            if let Some(idx) = long_hit {
                if sel_mode {
                    if let Some(prev) = self.extra.home.last_sel {
                        for k in prev.min(idx)..=prev.max(idx) {
                            if let Some(it) = list.get(k) { self.extra.home.sel.insert(it.path.clone()); }
                        }
                    } else if let Some(it) = list.get(idx) { self.extra.home.sel.insert(it.path.clone()); }
                } else if let Some(it) = list.get(idx) {
                    self.extra.home.sel.insert(it.path.clone());
                }
                self.extra.home.last_sel = Some(idx);
            } else if let Some(idx) = click_sel {
                if let Some(it) = list.get(idx) {
                    if !self.extra.home.sel.remove(&it.path) { self.extra.home.sel.insert(it.path.clone()); }
                    self.extra.home.last_sel = Some(idx);
                }
            }

            if let Some(p) = toggle_fav {
                if !self.extra.home.favs.remove(&p) { self.extra.home.favs.insert(p); }
                let v: Vec<String> = self.extra.home.favs.iter().cloned().collect();
                pf::favs_save(&v);
            }
            if let Some(p) = open_path {
                self.extra.home.recent.retain(|x| x != &p);
                self.extra.home.recent.insert(0, p.clone());
                self.extra.home.recent.truncate(50);
                pf::recent_save(&self.extra.home.recent);
                let nm = std::path::Path::new(&p).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "모델".into());
                self.fail = None;
                self.busy = Some((format!("{nm} 여는 중"), ui.input(|i| i.time)));
                pf::open_local(p);
            }
        });

        // 3. 하단 바: 선택 모드일 때는 All Reader식 멀티 액션 바([N개] 복사·이동·공유·삭제·×), 평상시에는 글자 바(홈·열기·이전·다음·즐겨찾기)
        let (nr, _) = ui.allocate_exact_size(vec2(rect.width(), nav_h), Sense::hover());
        ui.painter().rect_filled(nr, 0., Color32::from_rgb(20, 25, 34));
        ui.painter().line_segment([nr.left_top(), nr.right_top()], Stroke::new(1., Color32::from_rgb(45, 49, 58)));
        if !self.extra.home.sel.is_empty() {
            let cnt = self.extra.home.sel.len();
            let sel_paths: Vec<String> = self.extra.home.sel.iter().cloned().collect();
            let cnt_w = 48.0; let close_w = 40.0;
            let bw = ((rect.width() - cnt_w - close_w - 20.0) / 4.0).max(48.0);
            ui.painter().text(pos2(nr.left() + cnt_w * 0.5 + 4., nr.center().y), Align2::CENTER_CENTER, format!("{cnt}개"), FontId::proportional(13.5), Color32::from_rgb(56, 189, 248));
            let acts = [
                ("복사", Color32::from_rgb(2, 132, 199), 1),
                ("이동", Color32::from_rgb(22, 163, 74), 2),
                ("공유", Color32::from_rgb(109, 40, 217), 4),
                ("삭제", Color32::from_rgb(220, 38, 38), 3),
            ];
            for (i, &(lbl, bg, op)) in acts.iter().enumerate() {
                let x0 = nr.left() + cnt_w + 6. + (bw + 4.) * i as f32;
                let br = Rect::from_min_size(pos2(x0, nr.top() + 7.), vec2(bw, nav_h - 14.));
                let resp = ui.interact(br, ui.id().with(("hmop", i)), Sense::click());
                ui.painter().rect_filled(br, 8., bg);
                ui.painter().text(br.center(), Align2::CENTER_CENTER, lbl, FontId::proportional(13.5), Color32::WHITE);
                if resp.clicked() {
                    pf::file_op(op, &sel_paths);
                    self.extra.home.sel.clear();
                    self.extra.home.last_sel = None;
                }
            }
            let xr = Rect::from_min_size(pos2(nr.right() - close_w, nr.top()), vec2(close_w, nav_h));
            let qx = ui.interact(xr, ui.id().with("hmclose"), Sense::click());
            ui.painter().text(xr.center(), Align2::CENTER_CENTER, "×", FontId::proportional(20.), Color32::from_rgb(203, 213, 225));
            if qx.clicked() { self.extra.home.sel.clear(); self.extra.home.last_sel = None; }
        } else {
            let navs = ["홈", "열기", "이전", "다음", "즐겨찾기"];
            let nw = rect.width() / navs.len() as f32;
            for (i, &lbl) in navs.iter().enumerate() {
                let r = Rect::from_min_size(pos2(nr.left() + nw * i as f32, nr.top()), vec2(nw, nav_h));
                let resp = ui.interact(r, ui.id().with(("hnav", i)), Sense::click());
                let act = (i == 0 && self.extra.home.nav_tab == 0) || (i == 4 && self.extra.home.nav_tab == 1);
                let col = if act { Color32::from_rgb(55, 205, 105) } else { Color32::from_rgb(185, 193, 205) };
                ui.painter().text(r.center(), Align2::CENTER_CENTER, lbl, FontId::proportional(14.), col);
                if resp.clicked() {
                    match i {
                        0 => self.extra.home.nav_tab = 0,
                        1 => pf::open("pdf"),
                        2 => self.extra.home.ext_tab = (self.extra.home.ext_tab + tabs.len() - 1) % tabs.len(),
                        3 => self.extra.home.ext_tab = (self.extra.home.ext_tab + 1) % tabs.len(),
                        4 => self.extra.home.nav_tab = 1,
                        _ => {}
                    }
                }
            }
        }
    }
    #[cfg(not(target_os = "android"))] fn android_home(&mut self, ui: &mut Ui) { self.welcome(ui) }
    fn welcome(&mut self, ui: &mut Ui) { let busy = self.busy.clone(); ui.vertical_centered(|ui| { ui.add_space((ui.available_height() * 0.28).max(20.)); if let Some((t, _)) = busy { ui.add(Spinner::new().size(40.)); ui.add_space(10.); ui.label(RichText::new(t).size(16.)); return } let (r, _) = ui.allocate_exact_size(vec2(72., 72.), Sense::hover()); icons::draw(ui.painter(), r, "mode", ui.visuals().selection.stroke.color); ui.add_space(8.); ui.label(RichText::new("3D 뷰어").size(26.).strong()); if let Some(t) = &self.fail { ui.add_space(8.); ui.add(Label::new(RichText::new(t).size(14.).color(ui.visuals().error_fg_color)).wrap()); }
            if self.models.len() > 1 { self.model_combo(ui) } }); }
    fn model_combo(&mut self, ui: &mut Ui) { let mut c = self.cur; let nm = |i: usize, m: &v3d_core::doc::Model3d| format!("{}. {}{}", i + 1, if m.title.is_empty() { "3D 모델" } else { &m.title }, if m.page > 0 { format!(" ({}쪽)", m.page) } else { String::new() }); ComboBox::from_id_salt("mdl").width(ui.available_width().min(320.) - 10.).selected_text(self.models.get(c).map(|m| nm(c, m)).unwrap_or_default()).show_ui(ui, |ui| for (i, m) in self.models.iter().enumerate() { ui.selectable_value(&mut c, i, nm(i, m)); }); if c != self.cur { let t = ui.input(|i| i.time); self.select_model(c, t) } }
    // ---- 왼쪽 ----
    fn left_ui(&mut self, ui: &mut Ui, now: f64) { ui.add_space(4.); if self.models.len() > 1 { self.model_combo(ui) } ui.horizontal(|ui| { for (t, l) in [(Tab::Tree, "부품"), (Tab::Views, "뷰"), (Tab::Items, "측정")] { if ui.selectable_label(self.tab == t, RichText::new(l).size(14.)).clicked() { self.tab = t } } ui.with_layout(Layout::right_to_left(Align::Center), |ui| if small(ui, "x", "목록 닫기").clicked() { self.left = false }); }); ui.separator(); match self.tab { Tab::Tree => self.tree_ui(ui, now), Tab::Views => self.views_ui(ui, now), Tab::Items => self.items_ui(ui, now) } }
    fn tree_ui(&mut self, ui: &mut Ui, now: f64) { let s = self.m.as_ref().unwrap().scene.clone(); ui.horizontal(|ui| { { let w = ui.available_width() - 62.; field(ui, "find", &mut self.find, "부품 이름 찾기", 1, w) }; if small(ui, "eye", "모든 부품 보이기 (Shift+H)").clicked() { self.show_all() } if small(ui, "more", "트리 저장·펼치기").on_hover_cursor(CursorIcon::PointingHand).clicked() { self.extra.tree_menu = !self.extra.tree_menu } });
        if self.extra.tree_menu { ui.horizontal_wrapped(|ui| { if ui.small_button("모두 펼치기").clicked() { self.open_nodes = (0..s.nodes.len()).collect() } if ui.small_button("모두 접기").clicked() { self.open_nodes.clear() } if ui.small_button("CSV 저장").clicked() { pf::save("부품목록.csv", "text/csv", extra::tree_csv(self)) } if ui.small_button("XML 저장").clicked() { pf::save("부품목록.xml", "text/xml", extra::tree_xml(self)) } if ui.small_button("복사").clicked() { ui.ctx().copy_text(String::from_utf8_lossy(&extra::tree_csv(self)).trim_start_matches('\u{feff}').into()) } }); }
        let q = self.find.trim().to_lowercase(); let mut rows: Vec<(usize, usize)> = vec![]; if q.is_empty() { let mut st: Vec<(usize, usize)> = s.roots.iter().rev().map(|&r| (r, 0)).collect(); while let Some((i, d)) = st.pop() { rows.push((i, d)); if self.open_nodes.contains(&i) { st.extend(s.nodes[i].children.iter().rev().map(|&c| (c, d + 1))) } } } else { rows = s.nodes.iter().enumerate().filter(|n| n.1.name.to_lowercase().contains(&q)).map(|n| (n.0, 0)).collect(); ui.horizontal(|ui| { ui.label(format!("{}개 찾음", rows.len())); if !rows.is_empty() && ui.small_button("모두 선택").clicked() { self.sel = rows.iter().map(|r| r.0).collect() } }); }
        let prop = !self.sel.is_empty(); let h = if prop { (ui.available_height() * 0.55).max(90.) } else { ui.available_height() }; let rh = 22.; let mut sa = ScrollArea::both().id_salt("tree").auto_shrink([false, false]).max_height(h); if let Some(t) = self.scroll_to.take() { if let Some(k) = rows.iter().position(|r| r.0 == t) { sa = sa.vertical_scroll_offset((k as f32 * (rh + 1.) - h * 0.4).max(0.)) } }
        let mut hov = None; let si = self.sel.clone(); ui.scope(|ui| { ui.spacing_mut().item_spacing.y = 1.; sa.show_rows(ui, rh, rows.len(), |ui, rg| for &(i, d) in &rows[rg] { let n = &s.nodes[i]; ui.horizontal(|ui| { ui.set_height(rh); ui.spacing_mut().item_spacing.x = 3.; ui.add_space(d as f32 * 13.); let kids = !n.children.is_empty() && q.is_empty(); let (r, t) = ui.allocate_exact_size(vec2(14., rh), if kids { Sense::click() } else { Sense::hover() }); if kids { let o = self.open_nodes.contains(&i); let c = r.center(); let p = if o { [c + vec2(-4., -2.), c + vec2(4., -2.), c + vec2(0., 4.)] } else { [c + vec2(-2., -4.), c + vec2(4., 0.), c + vec2(-2., 4.)] }; ui.painter().add(Shape::convex_polygon(p.to_vec(), ui.visuals().weak_text_color(), Stroke::NONE)); if t.clicked() { if o { self.open_nodes.remove(&i); } else { self.open_nodes.insert(i); } } }
            let vis = self.st.visible(&s, i); let mut v = vis; if ui.add(Checkbox::without_text(&mut v)).on_hover_text("보이기·숨기기").changed() { self.show_node(i, v) } let ic = match n.kind { NodeKind::Light => "☼ ", NodeKind::Camera => "◎ ", NodeKind::Pmi => "⌀ ", _ => "" }; let nm = if n.name.is_empty() { "(이름 없음)" } else { &n.name }; let mut t = RichText::new(format!("{ic}{nm}")); if !vis { t = t.weak() } let r = ui.selectable_label(si.contains(&i), t); if r.hovered() { hov = Some(i) } if r.clicked() { let md = ui.input(|i| i.modifiers); if md.command { if !self.sel.remove(&i) { self.sel.insert(i); } } else if md.shift && self.extra.anchor.is_some() { let a = rows.iter().position(|r| Some(r.0) == self.extra.anchor); let b = rows.iter().position(|r| r.0 == i); if let (Some(a), Some(b)) = (a, b) { self.sel = rows[a.min(b)..=a.max(b)].iter().map(|r| r.0).collect() } } else { self.sel = [i].into(); self.extra.anchor = Some(i) } } if r.double_clicked() { self.sel = [i].into(); self.fit(true, now) } if r.secondary_clicked() && !self.sel.contains(&i) { self.sel = [i].into() } r.context_menu(|ui| self.part_menu(ui)); }); }) }); self.hover = hov.filter(|i| s.nodes[*i].mesh.is_some()); if prop { ui.separator(); ScrollArea::vertical().id_salt("prop").auto_shrink([false, false]).show(ui, |ui| self.prop_ui(ui)); } }
    fn prop_ui(&mut self, ui: &mut Ui) { let Some(m) = &self.m else { return }; let s = m.scene.clone(); let aux_ok = true; let it = self.sel_items(); let one = if self.sel.len() == 1 { self.sel.iter().next().copied() } else { None }; ui.label(RichText::new(match one { Some(i) => s.nodes[i].name.clone(), None => format!("{}개 선택", self.sel.len()) }).strong()); ui.horizontal_wrapped(|ui| { if ui.button("분리해서 보기").clicked() { self.isolate() } if ui.button("숨기기").clicked() { self.hide_sel() } if ui.button("확대").clicked() { let t = ui.input(|i| i.time); self.fit(true, t) } });
        let f = self.sel.iter().next().copied().unwrap(); let cur = self.st.nodes.get(&f).cloned().unwrap_or_default(); ui.horizontal(|ui| { ui.label("투명도"); let mut o = 100. - cur.opacity.unwrap_or(1.) * 100.; if ui.add(Slider::new(&mut o, 0.0..=95.).suffix("%").max_decimals(0)).changed() { self.each_sel(|n| n.opacity = if o < 0.5 { None } else { Some(1. - o / 100.) }) } }); ui.horizontal(|ui| { ui.label("색"); let mut c = cur.color.unwrap_or([0.75, 0.75, 0.78]); if ui.color_edit_button_rgb(&mut c).changed() { self.each_sel(|n| n.color = Some(c)) } if cur.color.is_some() && ui.small_button("원래 색").clicked() { self.each_sel(|n| n.color = None) } ui.label("표시"); let mut md = cur.mode; ComboBox::from_id_salt("pm").width(120.).selected_text(md.map(|m| m.ko()).unwrap_or("전체와 같게")).show_ui(ui, |ui| { ui.selectable_value(&mut md, None, "전체와 같게"); for x in Mode::ALL { ui.selectable_value(&mut md, Some(*x), x.ko()); } }); if md != cur.mode { self.each_sel(|n| n.mode = md) } });
        let tris: usize = it.iter().map(|&i| s.meshes[s.nodes[i].mesh.unwrap()].tris.len()).sum(); let pts = self.node_box(&it); Grid::new("pg").num_columns(2).spacing([10., 3.]).show(ui, |ui| { let mut row = |a: &str, b: String| { ui.label(RichText::new(a).weak()); ui.add(Label::new(b).wrap()); ui.end_row() }; row("삼각형", comma(tris)); if !pts.is_empty() { let (a, b) = pts.iter().fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |a, q| (a.0.min(*q), a.1.max(*q))); let d = b - a; let (k, u) = self.unit(); let g = self.set.digits; row("테두리 상자", format!("{:.g$} × {:.g$} × {:.g$} {u}", d.x * k, d.y * k, d.z * k)) }
            if aux_ok && it.len() <= 60 && tris <= 2_000_000 { let mut a = 0.; let mut v = 0.; let mut cl = true; for &i in &it { let w = self.worlds[i]; let ms = *self.mass.entry(i).or_insert_with(|| geom::mass(&s.meshes[s.nodes[i].mesh.unwrap()], &w)); a += ms.area; v += ms.volume.abs(); cl &= ms.closed } let (k, u) = self.unit(); if !it.is_empty() { row("표면적", format!("{:.*} {u}²", self.set.digits, a * k * k)); row("부피", if cl { format!("{:.*} {u}³", self.set.digits, v * k * k * k) } else { "닫힌 형상이 아니어서 계산 안 함".into() }) } }
            if let Some(i) = one { if let Some(mt) = s.nodes[i].mats.first().and_then(|&k| s.materials.get(k)) { row("재질", mt.name.clone()) } for (k, v) in &s.nodes[i].meta { row(k, v.clone()) } } }); }
    pub fn part_menu(&mut self, ui: &mut Ui) { let has = !self.sel.is_empty(); let now = ui.input(|i| i.time); ui.set_min_width(170.); ui.add_enabled_ui(has, |ui| { if ui.button(key("확대해서 보기 (F)")).clicked() { self.fit(true, now) } if ui.button(key("분리해서 보기 (I)")).clicked() { self.isolate() } if ui.button(key("숨기기 (H)")).clicked() { self.hide_sel() } let tr = self.sel.iter().next().and_then(|i| self.st.nodes.get(i)).and_then(|n| n.opacity).unwrap_or(1.) < 0.9; if ui.button(if tr { "불투명하게" } else { "투명하게" }).clicked() { self.each_sel(|n| n.opacity = if tr { None } else { Some(0.3) }) } ui.menu_button("렌더링 모드", |ui| { if ui.button("전체와 같게").clicked() { self.each_sel(|n| n.mode = None) } for m in Mode::ALL { if ui.button(m.ko()).clicked() { self.each_sel(|n| n.mode = Some(*m)) } } }); ui.menu_button("색 바꾸기", |ui| { if ui.button("원래 색").clicked() { self.each_sel(|n| n.color = None) } for (n, c) in [("빨강", [0.85, 0.2, 0.18]), ("주황", [0.95, 0.55, 0.15]), ("노랑", [0.95, 0.82, 0.2]), ("초록", [0.25, 0.65, 0.3]), ("파랑", [0.2, 0.45, 0.85]), ("보라", [0.55, 0.35, 0.75]), ("회색", [0.6, 0.62, 0.65])] { if ui.button(RichText::new(n).color(c32(c))).clicked() { self.each_sel(|x| x.color = Some(c)) } } }); }); ui.separator(); if let Some(p) = self.extra.imm.hit.filter(|_| self.extra.imm.on) { if ui.button("여기를 회전 중심으로").clicked() { self.pivot = Some(p); let mut c = self.st.cam; c.target = p; self.go(c, now) } } if ui.button("모두 보이기").clicked() { self.show_all() } if ui.button("부품 상태 되돌리기").clicked() { self.st.nodes = self.init.nodes.clone() } ui.checkbox(&mut self.set.labels, "부품 이름표"); if ui.button("화면에 맞추기").clicked() { self.fit(false, now) } }
    fn views_ui(&mut self, ui: &mut Ui, now: f64) { ui.horizontal(|ui| if ui.button("현재 화면 저장").clicked() { let n = (1..).map(|i| format!("새 뷰 {i}")).find(|n| self.views.iter().all(|v| &v.name != n)).unwrap(); self.views.push(SView { name: n.clone(), st: self.keep_st(), from_pdf: false }); self.cur_view = Some(self.views.len() - 1); self.rename = Some((self.views.len() - 1, n)) }); let mut del = None; ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| { for i in 0..self.views.len() { let v = self.views[i].clone(); ui.horizontal(|ui| { if let Some((k, t)) = &mut self.rename { if *k == i { let r = field(ui, "ren", t, "이름", 1, 150.); if !cfg!(target_os = "android") { r.request_focus() } if r.lost_focus() || ui.input(|i| i.key_pressed(Key::Enter)) || ui.small_button("확인").clicked() { let t = t.trim().to_string(); if !t.is_empty() { self.views[i].name = t } self.rename = None } return } }
            if ui.selectable_label(self.cur_view == Some(i), &v.name).clicked() { self.apply_view(i, now) } ui.with_layout(Layout::right_to_left(Align::Center), |ui| if v.from_pdf { if !self.models.get(self.cur).map(|m| m.views.is_empty()).unwrap_or(true) { ui.label(RichText::new("PDF").weak().size(11.)); } } else { if small(ui, "trash", "지우기").clicked() { del = Some(i) } if ui.small_button("이름").clicked() { self.rename = Some((i, v.name.clone())) } if ui.small_button("갱신").on_hover_text("지금 화면으로 바꾸기").clicked() { self.views[i].st = self.keep_st() } }); }); } if self.views.is_empty() { hint(ui, "저장된 뷰가 없습니다."); } }); if let Some(i) = del { self.views.remove(i); self.cur_view = None } }
    fn items_ui(&mut self, ui: &mut Ui, now: f64) { ui.horizontal_wrapped(|ui| { if ui.button("CSV 저장").clicked() { pf::save("측정목록.csv", "text/csv", extra::meas_csv(self)) } if ui.button("모두 지우기").clicked() { self.meas.clear(); self.notes.clear() } }); let mut dm = None; let mut dn = None; let mut conv = None; ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| { head(ui, &format!("측정 {}개", self.meas.len())); for i in 0..self.meas.len() { let t = self.mtext(&self.meas[i].r); ui.horizontal(|ui| { ui.label(format!("{}.", i + 1)); ui.label(t); ui.with_layout(Layout::right_to_left(Align::Center), |ui| { if small(ui, "trash", "지우기").clicked() { dm = Some(i) } if small(ui, "note", "주석으로 바꾸기").clicked() { conv = Some(i) } }) }); field(ui, &format!("m{i}"), &mut self.meas[i].text, "설명", 1, f32::INFINITY); } if self.meas.is_empty() { hint(ui, "위쪽 '측정'을 눌러 잴 수 있습니다.") } head(ui, &format!("주석 {}개", self.notes.len())); for i in 0..self.notes.len() { ui.horizontal(|ui| { let t = self.notes[i].text.lines().next().unwrap_or("").to_string(); if ui.selectable_label(false, format!("{}. {}", i + 1, if t.is_empty() { "(내용 없음)" } else { &t })).on_hover_text("주석을 달 때 화면으로 이동").clicked() { let c = self.show(self.notes[i].cam); self.go(c, now) } ui.with_layout(Layout::right_to_left(Align::Center), |ui| { if small(ui, "trash", "지우기").clicked() { dn = Some(i) } if ui.small_button("고치기").clicked() { self.dialog = Some(Dlg::Note(i)) } }) }); } if self.notes.is_empty() { hint(ui, "위쪽 '주석'을 누르고 모델을 누르세요.") } }); if let Some(i) = dm { self.meas.remove(i); } if let Some(i) = dn { self.notes.remove(i); } if let Some(i) = conv { let m = self.meas.remove(i); let t = self.mtext(&m.r); self.notes.push(Note { p: m.r.pts[0].lerp(m.r.pts[1], 0.5), text: if m.text.is_empty() { t } else { format!("{t}\n{}", m.text) }, cam: self.keep(self.st.cam), off: [36., -36.] }) } }
    // ---- 오른쪽 ----
    fn side_ui(&mut self, ui: &mut Ui, now: f64) { let t = match self.side { Side::Section => "단면", Side::Camera => "카메라", Side::Measure => "측정", Side::Explode => "분해 보기", Side::Settings => "설정", Side::Export => "내보내기", Side::Compare => "모델 비교", Side::Clash => "간섭 확인", Side::Script => "PDF의 JavaScript", _ => "" }; ui.add_space(4.); ui.horizontal(|ui| { ui.label(RichText::new(t).strong().size(16.)); ui.with_layout(Layout::right_to_left(Align::Center), |ui| if small(ui, "x", "닫기").clicked() { if self.side == Side::Measure { self.act = Act::None; self.picks.clear() } self.side = Side::None }); }); ui.separator(); ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| match self.side { Side::Section => self.section_ui(ui, now), Side::Camera => self.camera_ui(ui, now), Side::Measure => self.measure_ui(ui), Side::Explode => self.explode_ui(ui), Side::Settings => self.settings_ui(ui), Side::Export => extra::export_ui(self, ui), Side::Compare => extra::compare_ui(self, ui), Side::Clash => extra::clash_ui(self, ui), Side::Script => extra::script_ui(self, ui), _ => {} }); }
    fn section_ui(&mut self, ui: &mut Ui, now: f64) { let (c, r) = { let p = &self.m.as_ref().unwrap().prep; (p.center(), p.radius()) }; let (k, u) = self.unit(); let mut del = None; let nc = self.st.cuts.len(); for i in 0..nc { Frame::group(ui.style()).show(ui, |ui| { ui.set_width(ui.available_width()); let mut q = self.st.cuts[i].clone(); ui.horizontal(|ui| { ui.checkbox(&mut q.on, RichText::new(format!("단면 {}", i + 1)).strong()); ui.with_layout(Layout::right_to_left(Align::Center), |ui| if small(ui, "trash", "단면 지우기").clicked() { del = Some(i) }); });
            ui.horizontal(|ui| { for (l, a) in [("X", DVec3::X), ("Y", DVec3::Y), ("Z", DVec3::Z)] { if ui.selectable_label(q.n.dot(a).abs() > 0.99999, format!(" {l}축 ")).clicked() { q.n = a; q.p = c; self.extra.tilt.remove(&i); } } if ui.button("뒤집기").clicked() { q.flip = !q.flip } }); let mut o = (q.p - c).dot(q.n) * k; let lim = r * k; ui.horizontal(|ui| { ui.label("위치"); ui.spacing_mut().slider_width = (ui.available_width() - 90.).max(60.); if ui.add(Slider::new(&mut o, -lim..=lim).suffix(format!(" {u}")).max_decimals(3)).changed() { q.p = c + q.n * (o / k) } });
            let mut tl = self.extra.tilt.get(&i).copied().filter(|t| (tilt(t) - q.n).length() < 1e-6).unwrap_or((q.n, 0., 0.)); let mut ch = false; ui.horizontal(|ui| { ui.label("기울기 1"); ch |= ui.add(DragValue::new(&mut tl.1).suffix("°").speed(0.5).range(-180.0..=180.0)).changed(); ui.label("기울기 2"); ch |= ui.add(DragValue::new(&mut tl.2).suffix("°").speed(0.5).range(-180.0..=180.0)).changed() }); if ch { let o = (q.p - c).dot(q.n); q.n = tilt(&tl); q.p = c + q.n * o; self.extra.tilt.insert(i, tl); }
            ui.horizontal_wrapped(|ui| { if ui.selectable_label(self.act == Act::CutFace(i), "면에 맞추기").clicked() { self.act = Act::CutFace(i) } if ui.selectable_label(matches!(self.act, Act::Cut3(k, _) if k == i), "세 점에 맞추기").clicked() { self.act = Act::Cut3(i, vec![]) } if ui.button("정면으로 보기").clicked() { let d = q.dir(); self.look(d, now) } }); ui.horizontal(|ui| { ui.checkbox(&mut q.show_plane, "절단면"); ui.color_edit_button_rgb(&mut q.color); ui.add(Slider::new(&mut q.opacity, 0.0..=1.).show_value(false)).on_hover_text("절단면 불투명도") }); ui.horizontal(|ui| { ui.checkbox(&mut q.show_curve, "절단선"); ui.color_edit_button_rgb(&mut q.curve) }); if let Some(a) = self.careas.get(i).filter(|a| q.on && **a > 0.) { ui.label(format!("단면 넓이 {:.*} {u}²", self.set.digits, a * k * k)); if self.copen { ui.label(RichText::new("닫히지 않은 형상이 섞여 있어 넓이는 참고용입니다.").small().weak()); } } self.st.cuts[i] = q; }); } if let Some(i) = del { self.st.cuts.remove(i); self.extra.tilt.clear() }
        if nc < 3 && ui.button("+ 단면 추가").clicked() { let n = [DVec3::X, DVec3::Y, DVec3::Z].into_iter().find(|a| self.st.cuts.iter().all(|c| c.n.dot(*a).abs() < 0.9)).unwrap_or(DVec3::X); self.st.cuts.push(Cut::new(n, c)) } ui.separator(); ui.checkbox(&mut self.st.cap, "잘린 면 채우기 (단면 덮개)"); ui.checkbox(&mut self.st.cut_skip_sel, "선택한 부품은 자르지 않기"); let mut t = matches!(self.st.mode, Mode::Transparent); if ui.checkbox(&mut t, "투명하게 보기").changed() { self.st.mode = if t { Mode::Transparent } else { Mode::Solid } } hint(ui, "화면에서 화살표를 끌어 절단면을 옮길 수 있습니다.") }
    fn camera_ui(&mut self, ui: &mut Ui, now: f64) { let r = self.m.as_ref().unwrap().prep.radius(); let sp = r * 0.005; let mut c = self.st.cam; head(ui, "정해진 방향"); let up = self.up_axis(); let f = if up.z > 0.5 { -DVec3::Y } else { DVec3::Z }; ui.horizontal_wrapped(|ui| for (l, d) in [("앞", f), ("뒤", -f), ("왼쪽", -DVec3::X), ("오른쪽", DVec3::X), ("위", up), ("아래", -up), ("등각", f + DVec3::X + up * 0.8)] { if ui.button(l).clicked() { self.look(d, now) } }); if self.anim.is_some() { return }
        head(ui, "투영"); ui.horizontal(|ui| { ui.radio_value(&mut c.ortho, false, "원근"); ui.radio_value(&mut c.ortho, true, "직교") }); let mut fv = c.fov; if ui.add(Slider::new(&mut fv, 5.0..=120.).suffix("°").text("시야각")).changed() { let h = c.half_h(); c.fov = fv; c.dist = h / (fv.to_radians() * 0.5).tan() } head(ui, "카메라 위치"); let mut e = c.eye(); if vec3_ui(ui, &mut e, sp) { let u = c.up(); let d = e - c.target; if d.length() > r * 1e-6 { c.dist = d.length(); c.rot = iso_rot(d, u) } } head(ui, "바라보는 곳"); let e0 = c.eye(); let mut t = c.target; if vec3_ui(ui, &mut t, sp) { let u = c.up(); let d = e0 - t; if d.length() > r * 1e-6 { c.target = t; c.dist = d.length(); c.rot = iso_rot(d, u) } }
        head(ui, "기울임(롤)"); let z = c.rot * DVec3::Z; let base = iso_rot(z, up); let rel = base.inverse() * c.rot; let mut ro = 2. * rel.z.atan2(rel.w).to_degrees(); if ro > 180. { ro -= 360. } if ro < -180. { ro += 360. } if ui.add(Slider::new(&mut ro, -180.0..=180.).suffix("°")).changed() { c.rot = (base * DQuat::from_rotation_z(ro.to_radians())).normalize() } if ui.button("수평으로 맞추기").clicked() { c.rot = base } self.st.cam = c; head(ui, "모델에 맞추기"); if ui.selectable_label(self.act == Act::CamTarget, "누른 곳을 가운데로").clicked() { self.act = Act::CamTarget } if ui.selectable_label(self.act == Act::CamFace, "누른 면을 정면으로").clicked() { self.act = Act::CamFace } if ui.button("선택한 부품에 맞추기").clicked() { self.fit(true, now) } if ui.button("이 화면을 뷰로 저장").clicked() { self.tab = Tab::Views; self.left = true; let n = format!("카메라 {}", self.views.len() + 1); self.views.push(SView { name: n, st: self.keep_st(), from_pdf: false }) } }
    fn measure_ui(&mut self, ui: &mut Ui) { for (k, l, h) in [(Kind::Dist, "두 점 거리", "점·모서리·원 중심 사이"), (Kind::Perp, "수직 거리", "모서리나 면에서 점까지"), (Kind::Faces, "두 면 사이", "면과 면의 거리와 각도"), (Kind::Angle, "각도", "모서리나 면 두 개"), (Kind::Radius, "반지름·지름", "둥근 모서리나 원통")] { if ui.selectable_label(self.act == Act::Measure(k), RichText::new(l).size(14.)).on_hover_text(h).clicked() { self.act = Act::Measure(k); self.picks.clear() } } head(ui, "달라붙는 곳(스냅)"); let s = &mut self.set; ui.horizontal_wrapped(|ui| { ui.checkbox(&mut s.sv, "끝점"); ui.checkbox(&mut s.se, "모서리"); ui.checkbox(&mut s.sc, "원"); ui.checkbox(&mut s.ss, "외곽"); ui.checkbox(&mut s.sf, "면") }); ui.checkbox(&mut s.center, "원은 중심으로 재기"); ui.checkbox(&mut s.m_assist, "측정 보조 (원·끝점 1mm 자동 스냅)"); ui.add(Slider::new(&mut s.snap_px, 4.0..=40.).text("스냅 범위(점)").max_decimals(0)); head(ui, "표시"); ui.horizontal(|ui| { ui.label("소수 자리"); ui.add(DragValue::new(&mut s.digits).range(0..=6)); ui.label("각도"); ui.add(DragValue::new(&mut s.adigits).range(0..=6)); ui.label("색"); ui.color_edit_button_rgb(&mut s.mcol) }); if ui.button("단위와 축척…").clicked() { self.dialog = Some(Dlg::Unit) } if ui.button("측정 목록 보기").clicked() { self.left = true; self.tab = Tab::Items } let u3d = self.models.get(self.cur).map(|m| m.kind == v3d_core::doc::Kind::U3d).unwrap_or(false); if u3d { hint(ui, "U3D는 삼각형만 저장하므로 원과 반지름은 추정한 값입니다.") } }
    fn explode_ui(&mut self, ui: &mut Ui) { let n = self.m.as_ref().unwrap().prep.items.len(); if n < 2 { ui.label("부품이 하나뿐인 모델이라 분해할 수 없습니다."); return } let mut e = self.st.explode * 100.; if ui.add(Slider::new(&mut e, 0.0..=300.).suffix("%").text("벌리는 정도").max_decimals(0)).changed() { self.st.explode = e / 100. } ui.horizontal(|ui| { ui.label("방향"); for (i, l) in ["모든 방향", "X", "Y", "Z"].iter().enumerate() { ui.selectable_value(&mut self.st.explode_axis, i as u8, *l); } }); if ui.button("원래대로").clicked() { self.st.explode = 0. } hint(ui, "부품이 모델 가운데에서 바깥으로 벌어집니다.") }
    pub fn settings_ui(&mut self, ui: &mut Ui) { let ctx = ui.ctx().clone(); let s = &mut self.set; head(ui, "화면"); ui.horizontal(|ui| { ui.label("색"); let t = s.theme; for (i, l) in ["자동", "밝게", "어둡게"].iter().enumerate() { ui.selectable_value(&mut s.theme, i as u8, *l); } if t != s.theme { theme(&ctx, s.theme) } }); ui.checkbox(&mut s.full, "모든 도구 보이기"); ui.checkbox(&mut s.icon_text, "단추 이름 보이기"); ui.checkbox(&mut s.cube, "방향 큐브"); ui.checkbox(&mut s.axis, "좌표축"); ui.checkbox(&mut s.labels, "부품 이름표"); ui.checkbox(&mut s.tree_open, "열 때 목록 보이기"); if cfg!(target_os = "android") { ui.checkbox(&mut s.land_full, "가로일 때 전체 화면"); } head(ui, "움직임"); ui.checkbox(&mut s.trans, "뷰를 바꿀 때 부드럽게 이동"); if !cfg!(target_os = "android") { ui.checkbox(&mut s.zoom_inv, "휠 확대 방향 반대로"); } ui.add(Slider::new(&mut s.walk, 0.1..=5.).logarithmic(true).text("걷기·날기 속도")); ui.horizontal(|ui| { ui.label("위쪽 축"); for (i, l) in ["자동", "Z", "Y"].iter().enumerate() { ui.selectable_value(&mut s.up, i as u8, *l); } }); head(ui, "3D 표시"); ui.checkbox(&mut s.double_sided, "양면 렌더링"); ui.checkbox(&mut s.cross, "점을 십자로 표시"); ui.checkbox(&mut s.m_assist, "측정 보조 (원·끝점 1mm 자동 스냅)"); ui.checkbox(&mut s.lod, "큰 모델은 움직일 때 간략하게"); if s.lod { ui.add(Slider::new(&mut s.min_fps, 5.0..=60.).text("이보다 느리면(fps)").max_decimals(0)); }
        let mut pmi = !self.extra.hide_pmi; if ui.checkbox(&mut pmi, "치수·공차(PMI) 보이기").changed() { self.extra.hide_pmi = !pmi; if let Some(m) = &self.m { let v: Vec<usize> = m.scene.nodes.iter().enumerate().filter(|n| n.1.kind == NodeKind::Pmi).map(|n| n.0).collect(); for i in v { self.st.nodes.entry(i).or_default().visible = Some(pmi) } } } let s = &mut self.set; head(ui, "파일"); ui.checkbox(&mut s.autosave, if cfg!(target_arch = "wasm32") { "작업을 이 브라우저에 임시 보관" } else if cfg!(target_os = "android") { "작업을 앱 안에 자동 보관" } else { "작업을 PDF 옆에 자동 저장 (.3dview)" }); if !cfg!(target_arch = "wasm32") && !cfg!(target_os = "android") { ui.horizontal(|ui| { ui.label("PDF를 열 때"); for (i, l) in ["프로그램", "웹브라우저", "매번 묻기"].iter().enumerate() { ui.selectable_value(&mut s.open_with, i as u8, *l); } }); } ui.checkbox(&mut s.js, "PDF의 JavaScript 실행 허용"); hint(ui, "출처를 믿을 수 있는 파일에서만 켜세요."); if let Some(m) = &self.m { ui.separator(); hint(ui, &format!("그래픽: {}", self.gpu(|r| r.adapter.clone()))); hint(ui, &format!("부품 {}개 · 재질 {}개", m.prep.items.len(), m.scene.materials.len())); } }
    // ---- 창 ----
    fn dialogs(&mut self, ctx: &Context, now: f64) { let mut close = false; let w = ctx.content_rect().width(); let win = |t: &str| Window::new(t.to_string()).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, vec2(0., 0.)).default_width((w - 30.).min(380.)); let mut d = self.dialog.take(); match &mut d { None => return self.toasts(ctx), Some(Dlg::Unit) => { win("단위와 축척").show(ctx, |ui| { let known = self.m.as_ref().and_then(|m| m.unit_m); if let Some(k) = known { ui.label(format!("이 파일의 길이 1은 {} mm입니다.", k * 1000.)); } else { ui.label("이 파일에는 길이 단위가 적혀 있지 않습니다."); ui.label("모델의 길이 1이 실제로 얼마인지 정해 주세요."); ui.horizontal(|ui| { for (l, v) in [("1 mm", 1.), ("1 cm", 10.), ("1 m", 1000.), ("1 inch", 25.4)] { if ui.selectable_label((self.set.scale_mm - v).abs() < 1e-9, l).clicked() { self.set.scale_mm = v } } }); ui.horizontal(|ui| { ui.label("직접 입력"); ui.add(DragValue::new(&mut self.set.scale_mm).range(1e-9..=1e9).speed(0.1).suffix(" mm")); }); if let Some(m) = &self.m { let s = m.prep.bounds.1 - m.prep.bounds.0; let k = self.set.scale_mm; ui.label(format!("이때 모델 전체 크기: {:.1} × {:.1} × {:.1} mm", s.x * k, s.y * k, s.z * k)); } } ui.separator(); ui.horizontal(|ui| { ui.label("표시 단위"); for (i, l) in ["자동", "mm", "cm", "m", "in", "ft", "µm"].iter().enumerate() { ui.selectable_value(&mut self.set.unit, i as u8, *l); } }); if ui.button("확인").clicked() { self.set.asked = true; close = true } }); }
            Some(Dlg::Note(i)) => { let i = *i; win("주석").show(ctx, |ui| { if let Some(n) = self.notes.get_mut(i) { let r = field(ui, &format!("n{i}"), &mut n.text, "내용을 쓰세요", 4, f32::INFINITY); if n.text.is_empty() && !r.has_focus() { r.request_focus() } } else { close = true } ui.horizontal(|ui| { if ui.button("확인").clicked() { close = true } if ui.button("주석 지우기").clicked() { if i < self.notes.len() { self.notes.remove(i); } close = true } }) }); }
            Some(Dlg::OpenWith(p)) => { let p = p.clone(); win("어떻게 볼까요?").show(ctx, |ui| { ui.label("모델을 볼 방법을 고르세요. 설정에서 언제든 바꿀 수 있습니다."); ui.add_space(6.); for (i, l, h) in [(0u8, "프로그램으로 보기", "가장 빠르고 큰 모델에 강합니다."), (1, "웹브라우저로 보기", "브라우저 창에서 같은 기능으로 봅니다."), (2, "매번 묻기", "열 때마다 고릅니다.")] { ui.radio_value(&mut self.set.open_with, i, l); hint(ui, h) } if ui.button("확인").clicked() { self.set.asked_open = true; self.extra.chosen = true; if self.set.open_with == 1 && !p.is_empty() { extra::web_from_file(self, p.clone()) } else if !p.is_empty() && self.m.is_none() { pf::load_path(&p) } close = true } }); }
            Some(Dlg::About) => { win("프로그램 정보").show(ctx, |ui| { ui.label(RichText::new("3D 뷰어 1.3").strong().size(17.)); ui.label(format!("{} 버전 · 제작 Shin Bosung", pf::NAME)); ui.label("파일은 기기 안에서만 처리하고 밖으로 보내지 않습니다."); ui.label("원본 파일은 고치지 않습니다. 3D PDF, STP, GLB, STL, OBJ 파일을 엽니다."); ui.add_space(4.); hint(ui, "글꼴: Noto Sans KR (SIL OFL 1.1) · 화면: egui, wgpu (MIT/Apache-2.0)"); if ui.button("닫기").clicked() { close = true } }); }
            Some(Dlg::Text(t, b)) => { let t = t.clone(); win(&t).show(ctx, |ui| { ScrollArea::vertical().max_height(ctx.content_rect().height() * 0.65).show(ui, |ui| if b.is_empty() { self.settings_ui(ui) } else { ui.label(b.as_str()); }); if ui.button("닫기").clicked() { close = true; if b.is_empty() { self.side = Side::None } } }); } }
        let _ = now; if !close && self.dialog.is_none() { self.dialog = d } self.toasts(ctx) }
    fn toasts(&mut self, ctx: &Context) { if let Some((t, e, _)) = self.toast.clone() { Area::new(Id::new("toast")).anchor(Align2::CENTER_BOTTOM, vec2(0., if self.extra.imm.menu { -46. - MENU_H } else { -46. })).order(Order::Foreground).show(ctx, |ui| Frame::popup(ui.style()).fill(if e { Color32::from_rgb(150, 45, 35) } else { Color32::from_rgb(40, 60, 90) }).inner_margin(10.).show(ui, |ui| { let s = t.chars().count() < 24; if !s { ui.set_min_width((ctx.content_rect().width() * 0.8).min(300.)) } let l = Label::new(RichText::new(t).color(Color32::WHITE)).sense(Sense::click()); /* 짧은 안내는 한 줄로 */ if ui.add(if s { l.extend() } else { l }).clicked() { self.toast = None } })); } if let Some((t, f)) = self.extra.progress.clone() { Area::new(Id::new("prog")).anchor(Align2::CENTER_TOP, vec2(0., 70.)).order(Order::Foreground).show(ctx, |ui| Frame::popup(ui.style()).inner_margin(10.).show(ui, |ui| { ui.label(t); ui.add(ProgressBar::new(f).desired_width(220.)); if ui.button("그만하기").clicked() { self.extra.cancel() } })); ctx.request_repaint() } }
    // ---- 3D 위에 그리기 ----
    /// 가려지지 않는 3D 영역(카메라 구멍과 메뉴를 뺀 곳)
    fn hud(&self) -> Rect { let mut r = self.vrect; if self.extra.imm.on { let [a, b, c, d] = self.inset; r.min += vec2(a, b); r.max -= vec2(c, d); if self.extra.imm.menu { r.max.y -= MENU_H } } r }
    fn marks(&self) -> bool { !self.extra.imm.on || self.extra.imm.menu }
    fn cube_on(&self) -> bool { self.set.cube && self.marks() && !(self.extra.imm.on && (self.side != Side::None || self.left)) }
    fn cube_rect(&self) -> Rect { let r = self.hud(); let s = if r.width() < 500. { 74. } else { 96. }; Rect::from_min_size(pos2(r.right() - s - 8., r.top() + if self.extra.imm.on { 16. } else { 8. }), vec2(s, s)) }
    fn faces(&self) -> [(DVec3, &'static str); 6] { let u = self.up_axis(); let f = if u.z > 0.5 { -DVec3::Y } else { DVec3::Z }; [(f, "앞"), (-f, "뒤"), (-DVec3::X, "좌"), (DVec3::X, "우"), (u, "위"), (-u, "아래")] }
    fn cube_poly(&self, n: DVec3) -> Option<([Pos2; 4], DVec3, DVec3)> { let inv = self.st.cam.rot.inverse(); if (inv * n).z < 0.05 { return None } let r = self.cube_rect(); let k = r.width() as f64 * 0.31; let a = if n.z.abs() > 0.5 { DVec3::X } else { DVec3::Z }; let b = n.cross(a); let q = |v: DVec3| { let p = inv * v; r.center() + vec2((p.x * k) as f32, (-p.y * k) as f32) }; Some(([q(n + a + b), q(n - a + b), q(n - a - b), q(n + a - b)], a, b)) }
    fn cube_hit(&self, p: Pos2) -> Option<DVec3> { if !self.cube_on() || !self.cube_rect().contains(p) { return None } for (n, _) in self.faces() { if let Some((q, a, b)) = self.cube_poly(n) { let o = q[2]; let (u, v) = (q[1] - q[2], q[3] - q[2]); let det = u.x * v.y - u.y * v.x; if det.abs() < 1. { continue } let d = p - o; let s = (d.x * v.y - d.y * v.x) / det; let t = (u.x * d.y - u.y * d.x) / det; if (0.0..=1.).contains(&s) && (0.0..=1.).contains(&t) { let e = |x: f32| if x < 0.22 { -1. } else if x > 0.78 { 1. } else { 0. }; return Some(n + b * e(s) + a * e(t)) } } } None }
    pub fn cube_click(&mut self, p: Pos2, now: f64) -> bool { match self.cube_hit(p) { Some(d) => { self.look(d, now); true } None => false } }
    fn cut_handle(&self, i: usize) -> Option<(Pos2, Pos2, DVec3, DVec3)> { let c = self.st.cuts.get(i)?; if !c.on || !c.show_plane { return None } let p = &self.m.as_ref()?.prep; let q = p.center() - c.n * c.n.dot(p.center() - c.p); let l = self.px_size(q) * 58.; Some((self.to_screen(q)?, self.to_screen(q + c.n * l)?, q, c.n)) }
    /// 단면 화살표와 이름표 끌기. 끌고 있으면 카메라를 움직이지 않는다.
    pub fn gizmo(&mut self, ui: &mut Ui, resp: &Response) -> bool { if ui.input(|i| i.multi_touch().is_some()) { self.cut_drag = None; self.extra.drag_label = None; return false } let pp = ui.input(|i| i.pointer.press_origin()); if resp.drag_started() { if let Some(p) = pp { if self.cube_on() && self.cube_hit(p).is_some() { return false } for i in 0..self.st.cuts.len() { if let Some((a, b, _, _)) = self.cut_handle(i) { if p.distance(b) < 16. || dseg(p, a, b) < 8. { self.cut_drag = Some(i) } } } if self.cut_drag.is_none() { if let Some(l) = self.extra.label_at.iter().find(|l| l.0.contains(p)) { self.extra.drag_label = Some((l.1, l.2)) } } } } if !resp.dragged() { self.cut_drag = None; self.extra.drag_label = None; return false } let d = resp.drag_delta(); if let Some(i) = self.cut_drag { if let Some((a, _, q, n)) = self.cut_handle(i) { let l = self.px_size(q) * 40.; if let Some(b) = self.to_screen(q + n * l) { let s = b - a; let k = if s.length() > 6. { (d.dot(s) / s.length_sq()) as f64 * l } else { -d.y as f64 * self.px_size(q) }; let p = &self.m.as_ref().unwrap().prep; let (c, r) = (p.center(), p.radius()); let o = ((q - c).dot(n) + k).clamp(-r, r); let cu = &mut self.st.cuts[i]; cu.p = c + n * o } } return true } if let Some((k, i)) = self.extra.drag_label { let o = if k == 0 { self.meas.get_mut(i).map(|m| &mut m.off) } else { self.notes.get_mut(i).map(|m| &mut m.off) }; if let Some(o) = o { o[0] += d.x; o[1] += d.y } return true } false }
    pub fn overlay(&mut self, ui: &mut Ui, resp: &Response) { let p = ui.painter().with_clip_rect(self.vrect); let f = FontId::proportional(13.); let hp = resp.hover_pos(); let mut labs: Vec<(Rect, u8, usize)> = vec![];
        if self.set.labels { let s = self.m.as_ref().unwrap().scene.clone(); let it: Vec<usize> = self.m.as_ref().unwrap().prep.items.clone(); let mut used: Vec<Rect> = vec![]; for i in it.into_iter().filter(|&i| self.st.visible(&s, i)).take(400) { let bb = self.m.as_ref().unwrap().prep.mesh_bb[s.nodes[i].mesh.unwrap()]; let q = self.worlds[i].transform_point3(((bb.0 + bb.1) * 0.5).as_dvec3()); if let Some(a) = self.to_screen(q) { let g = p.layout_no_wrap(s.nodes[i].name.clone(), FontId::proportional(11.5), Color32::from_rgb(25, 35, 50)); let r = Rect::from_center_size(a, g.size() + vec2(8., 4.)); if used.iter().any(|u| u.intersects(r)) { continue } used.push(r); p.rect(r, 3., Color32::from_rgba_unmultiplied(255, 255, 255, 215), Stroke::new(1., Color32::from_gray(150)), StrokeKind::Inside); p.galley(r.min + vec2(4., 2.), g, Color32::BLACK); } } }
        for i in 0..self.st.cuts.len() { if let Some((a, b, _, _)) = self.cut_handle(i) { let c = Color32::from_rgb(20, 105, 215); p.circle_filled(a, 4., c); p.line_segment([a, b], Stroke::new(3., c)); let d = (b - a).normalized(); let n = d.rot90(); if d.is_finite() { p.add(Shape::convex_polygon(vec![b + d * 12., b + n * 7., b - n * 7.], c, Stroke::NONE)); } } }
        let mc = c32(self.set.mcol); let lab = |c: Pos2, t: String, col: Color32| { let g = p.layout(t, f.clone(), Color32::from_rgb(20, 30, 45), 260.); let r = Rect::from_center_size(c, g.size() + vec2(12., 6.)); p.rect(r, 4., Color32::from_rgba_unmultiplied(255, 255, 255, 235), Stroke::new(1.4, col), StrokeKind::Inside); p.galley(r.min + vec2(6., 3.), g, Color32::BLACK); r };
        for (i, m) in self.meas.iter().enumerate() { let q = &m.r.pts; let (Some(a), Some(b)) = (self.to_screen(q[0]), self.to_screen(q[1])) else { continue }; let st = Stroke::new(2., mc); if m.r.kind == Kind::Radius && q.len() > 2 { let r = q[1] - q[0]; let w = q[2].normalize_or(DVec3::Z).cross(r); let pts: Vec<Pos2> = (0..=48).filter_map(|k| { let t = k as f64 / 48. * std::f64::consts::TAU; self.to_screen(q[0] + r * t.cos() + w * t.sin()) }).collect(); if pts.len() > 2 { p.add(Shape::line(pts, Stroke::new(1.4, mc))); } } if m.r.kind == Kind::Perp || m.r.kind == Kind::Faces { if let Some(o) = q.get(2).and_then(|x| self.to_screen(*x)) { p.extend(Shape::dashed_line(&[o, a], Stroke::new(1.2, mc), 5., 4.)); } } if m.r.kind == Kind::Angle { p.extend(Shape::dashed_line(&[a, b], st, 6., 4.)) } else { p.line_segment([a, b], st); } for x in [a, b] { p.circle_filled(x, 3.5, mc); } let mid = a + (b - a) * 0.5; let c = mid + vec2(m.off[0], m.off[1] - 16.); if (c - mid).length() > 40. { p.line_segment([mid, c], Stroke::new(1., mc)); } let mut t = self.mtext(&m.r); if !m.text.is_empty() { t = format!("{t}\n{}", m.text) } labs.push((lab(c, t, mc), 0, i)) }
        let nc = Color32::from_rgb(205, 120, 10); for (i, n) in self.notes.iter().enumerate() { let Some(a) = self.to_screen(n.p) else { continue }; let c = a + vec2(n.off[0], n.off[1]); p.line_segment([a, c], Stroke::new(1.4, nc)); p.circle_filled(a, 4., nc); labs.push((lab(c, if n.text.is_empty() { format!("주석 {}", i + 1) } else { n.text.clone() }, nc), 1, i)) } self.extra.label_at = labs;
        for k in &self.picks { if let Some(a) = self.to_screen(v3d_core::measure::rep(k, self.set.center)) { p.circle_filled(a, 5., mc); } } if let Act::Cut3(_, v) = &self.act { for q in v { if let Some(a) = self.to_screen(*q) { p.circle_filled(a, 5., mc); } } }
        if let Some(k) = &self.hpick { let hc = Color32::from_rgb(235, 90, 20); let uc = self.use_center_for(k); let rp = v3d_core::measure::rep(k, uc); if let Some(a) = self.to_screen(rp) { let t = match k.ent { Ent::Point => { p.rect_stroke(Rect::from_center_size(a, vec2(11., 11.)), 0., Stroke::new(2., hc), StrokeKind::Middle); "점" } Ent::Line { a: x, b: y } => { if let (Some(x), Some(y)) = (self.to_screen(x), self.to_screen(y)) { p.line_segment([x, y], Stroke::new(3., hc)); } "모서리" } Ent::Circle { c, n, r, cyl, .. } => { let c = if cyl { c + n * (k.p - c).dot(n) } else { c }; let u = n.any_orthonormal_vector() * r; let w = n.cross(u); let v: Vec<Pos2> = (0..=48).filter_map(|i| { let t = i as f64 / 48. * std::f64::consts::TAU; self.to_screen(c + u * t.cos() + w * t.sin()) }).collect(); if v.len() > 2 { p.add(Shape::line(v, Stroke::new(2.5, hc))); } if uc { if let Some(c) = self.to_screen(c) { p.circle_filled(c, 4., hc); p.line_segment([c - vec2(8., 0.), c + vec2(8., 0.)], Stroke::new(1.5, hc)); p.line_segment([c - vec2(0., 8.), c + vec2(0., 8.)], Stroke::new(1.5, hc)); } if cyl { "원통 중심" } else { "원 중심" } } else { p.rect_stroke(Rect::from_center_size(a, vec2(11., 11.)), 0., Stroke::new(2., hc), StrokeKind::Middle); "곡선 위 점" } } Ent::Plane { n } => { let l = self.px_size(k.p) * 30.; if let Some(b) = self.to_screen(k.p + n * l) { p.arrow(a, b - a, Stroke::new(2., hc)); } "평면" } Ent::Face { .. } => { p.circle_stroke(a, 5., Stroke::new(2., hc)); "곡면" } }; p.text(a + vec2(12., -14.), Align2::LEFT_BOTTOM, t, FontId::proportional(12.), hc); if let Some(q) = self.picks.first() { if let Some(b) = self.to_screen(v3d_core::measure::rep(q, self.set.center)) { p.extend(Shape::dashed_line(&[b, a], Stroke::new(1.3, mc), 5., 4.)) } } } }
        if self.set.axis && self.marks() { let o = self.hud().left_bottom() + vec2(44., -44.); let inv = self.st.cam.rot.inverse(); let mut ax = [(DVec3::X, "X", Color32::from_rgb(210, 50, 45)), (DVec3::Y, "Y", Color32::from_rgb(40, 150, 60)), (DVec3::Z, "Z", Color32::from_rgb(45, 95, 215))].map(|(d, l, c)| (inv * d, l, c)); ax.sort_by(|a, b| a.0.z.total_cmp(&b.0.z)); for (v, l, c) in ax { let e = o + vec2(v.x as f32, -v.y as f32) * 27.; p.line_segment([o, e], Stroke::new(2.4, c)); p.text(o + vec2(v.x as f32, -v.y as f32) * 36., Align2::CENTER_CENTER, l, FontId::proportional(12.), c); } }
        if self.cube_on() { let h = hp.and_then(|q| self.cube_hit(q)); for (n, l) in self.faces() { if let Some((q, _, _)) = self.cube_poly(n) { let z = (self.st.cam.rot.inverse() * n).z as f32; let on = h.map(|h| h.dot(n) > 0.5).unwrap_or(false); let g = (200. + 45. * z) as u8; let col = if on { Color32::from_rgb(150, 195, 245) } else { Color32::from_rgba_unmultiplied(g - 8, g - 3, g, 235) }; p.add(Shape::convex_polygon(q.to_vec(), col, Stroke::new(1.2, Color32::from_rgb(95, 110, 130)))); if z > 0.3 { let c = q.iter().fold(Vec2::ZERO, |a, b| a + b.to_vec2()) / 4.; p.text(c.to_pos2(), Align2::CENTER_CENTER, l, FontId::proportional(13.), Color32::from_rgb(30, 45, 65)); } } } }
        if self.anim_len() > 0. && self.marks() { let r = self.hud(); let w = (r.width() - 40.).min(520.); Area::new(Id::new("anim")).fixed_pos(pos2(r.center().x - w / 2., r.bottom() - 48.)).show(ui.ctx(), |ui| Frame::popup(ui.style()).show(ui, |ui| ui.horizontal(|ui| { if small(ui, if self.playing { "pause" } else { "play" }, "재생·멈춤 (Space)").clicked() { self.playing = !self.playing } let l = self.anim_len(); ui.spacing_mut().slider_width = w - 190.; ui.add(Slider::new(&mut self.st.time, 0.0..=l).show_value(false)); ui.label(format!("{:.1} / {:.1}초", self.st.time, l)); ComboBox::from_id_salt("spd").width(54.).selected_text(format!("{}배", self.speed)).show_ui(ui, |ui| for v in [0.25, 0.5, 1., 2., 4.] { ui.selectable_value(&mut self.speed, v, format!("{v}배")); }) }))); }
        if resp.hovered() && matches!(self.act, Act::Measure(_) | Act::Note | Act::CutFace(_) | Act::Cut3(..) | Act::CamTarget | Act::CamFace) { ui.ctx().set_cursor_icon(CursorIcon::Crosshair) } else if resp.dragged() { ui.ctx().set_cursor_icon(CursorIcon::Grabbing) } let _ = DMat4::IDENTITY; }
}
fn draw_star(p: &Painter, c: Pos2, r: f32, filled: bool) {
    let mut pts = Vec::with_capacity(10);
    for i in 0..10 {
        let a = (-90.0_f32 + i as f32 * 36.0).to_radians();
        let rad = if i % 2 == 0 { r } else { r * 0.45 };
        pts.push(c + vec2(a.cos() * rad, a.sin() * rad));
    }
    if filled {
        let col = Color32::from_rgb(245, 185, 40);
        // 5개의 삼각형으로 오목 5각 별을 깔끔하게 채운다
        for i in 0..5 {
            let a = pts[i * 2]; let b = pts[i * 2 + 1]; let d = pts[(i * 2 + 9) % 10];
            p.add(Shape::convex_polygon(vec![c, d, a, b], col, Stroke::NONE));
        }
    } else {
        p.add(Shape::closed_line(pts, Stroke::new(1.5, Color32::from_rgb(135, 143, 156))));
    }
}
fn fmt_size(sz: u64) -> String {
    if sz >= 1_048_576 { format!("{:.1} MB", sz as f64 / 1_048_576.0) }
    else if sz >= 1024 { format!("{:.0} KB", sz as f64 / 1024.0) }
    else { format!("{sz} B") }
}
fn fmt_time(sec: i64) -> String {
    use chrono::{Local, TimeZone};
    match Local.timestamp_opt(sec, 0).single() {
        Some(dt) => {
            let now = Local::now();
            if dt.date_naive() == now.date_naive() { dt.format("오늘 %H:%M").to_string() }
            else { dt.format("%Y.%m.%d").to_string() }
        }
        None => String::new(),
    }
}
/// 글자 입력칸. 안드로이드는 한글 입력을 위해 시스템 입력창을 띄운다.
pub fn field(ui: &mut Ui, key: &str, t: &mut String, hint: &str, rows: usize, w: f32) -> Response { #[cfg(target_os = "android")] { let id = ui.id().with(key); let k = (id.value() >> 1) as i64; let mut g = pf::ANS.lock().unwrap(); if g.as_ref().map(|a| a.0 == k).unwrap_or(false) { *t = g.take().unwrap().1 } drop(g); let w = if w.is_finite() { w } else { ui.available_width() }; let show = if t.is_empty() { RichText::new(hint).weak() } else { RichText::new(t.as_str()) }; let r = ui.add_sized([w, 24. * rows.min(3) as f32], Button::new(show).wrap_mode(if rows > 1 { TextWrapMode::Wrap } else { TextWrapMode::Truncate })); if r.clicked() { pf::ask(k, hint, t, rows > 1) } r } #[cfg(not(target_os = "android"))] { let _ = key; let e = if rows > 1 { TextEdit::multiline(t).desired_rows(rows) } else { TextEdit::singleline(t) }; ui.add(e.hint_text(hint).desired_width(w)) } }
fn tilt(t: &(DVec3, f64, f64)) -> DVec3 { let a = t.0.any_orthonormal_vector(); let b = t.0.cross(a); (DQuat::from_axis_angle(b, t.2.to_radians()) * DQuat::from_axis_angle(a, t.1.to_radians()) * t.0).normalize() }
fn dseg(p: Pos2, a: Pos2, b: Pos2) -> f32 { let d = b - a; let t = ((p - a).dot(d) / d.length_sq().max(1e-6)).clamp(0., 1.); p.distance(a + d * t) }
pub fn comma(n: usize) -> String { let s = n.to_string(); let mut o = String::new(); for (i, c) in s.chars().enumerate() { if i > 0 && (s.len() - i) % 3 == 0 { o.push(',') } o.push(c) } o }
fn drop_file(f: std::sync::Arc<dyn DroppedFile>) { #[cfg(target_os = "android")] let _ = f; #[cfg(not(any(target_arch = "wasm32", target_os = "android")))] { let p = f.path().to_path_buf(); if p.is_absolute() { pf::read(p) } else { match f.bytes() { Ok(data) => pf::push(pf::Ev::File(pf::File { name: p.to_string_lossy().into(), path: None, data })), Err(e) => pf::push(pf::Ev::Error(e)) } } } #[cfg(target_arch = "wasm32")] wasm_bindgen_futures::spawn_local(async move { let n = f.path().to_string_lossy().to_string(); match f.bytes_async().await { Ok(d) => pf::push(pf::Ev::File(pf::File { path: Some(format!("{n}|{}", d.len())), name: n, data: d })), Err(e) => pf::push(pf::Ev::Error(e)) } }); }
/// 휴대폰에는 키보드가 없으므로 메뉴 글에서 단축키를 뺀다.
fn key(t: &str) -> &str { if cfg!(target_os = "android") { t.rsplit_once(" (").map_or(t, |x| x.0) } else { t } }
#[cfg(target_os = "android")] pub const HELP: &str = "【움직이기】\n· 한 손가락으로 끌기: 돌리기\n· 두 손가락으로 끌기: 옮기기\n· 두 손가락 벌리기·오므리기: 확대·축소\n· 두 손가락 비틀기: 화면 안에서 기울이기\n· 두 번 누르기(세로 화면): 그 자리를 회전 중심으로, 빈 곳은 전체 맞춤\n\n【가로 화면】\n· 눕히면 모델만 화면 가득 보입니다.\n· 두 번 연속 누르면 메뉴가 나오고 4초 뒤 사라집니다.\n· 메뉴를 옆으로 밀면 나머지 기능이 나옵니다.\n\n【부품】\n· 누르기: 선택\n· 길게 누르기: 부품 메뉴(확대, 숨기기, 투명, 색)\n\n【단면과 측정】\n· 단면은 화면의 파란 화살표를 끌어 옮깁니다.\n· 측정은 종류를 고른 뒤 모델을 차례로 누릅니다.\n· 뒤로 가기: 측정 취소, 열린 창 닫기\n\n【저장】\n· 작업은 앱 안에 자동으로 보관됩니다.\n· 원본 파일은 바뀌지 않습니다.";
#[cfg(not(target_os = "android"))] pub const HELP: &str = "【보기】\n· 왼쪽 단추로 끌기: 고른 방법으로 움직이기\n· 오른쪽(또는 가운데) 단추로 끌기, Shift+끌기: 이동\n· 휠: 커서 위치를 기준으로 확대·축소\n· 두 번 누르기: 그 자리를 회전 중심으로, 빈 곳은 전체 맞춤\n· 방향키: 회전, Shift+방향키: 이동\n· 휴대폰: 한 손가락 회전, 두 손가락 이동·확대\n· 휴대폰 가로 화면: 두 번 연속 누르면 메뉴, 길게 누르면 부품 메뉴\n\n【부품】\n· 누르기: 선택, Ctrl+누르기: 여러 개 선택\n· F 확대, H 숨기기, I 분리해서 보기, Shift+H 모두 보이기\n\n【단면과 측정】\n· C 단면, M 측정, Esc 그만하기\n· 단면은 화면의 파란 화살표를 끌어 옮깁니다.\n· 측정할 때 Ctrl을 누르면 스냅이 꺼집니다.\n\n【뷰와 저장】\n· Home 기본 뷰, Page Up/Down 이전·다음 뷰, P 직교·원근\n· Ctrl+S 작업 저장, Ctrl+Z 취소, Ctrl+Y 다시\n· 원본 PDF는 바뀌지 않습니다.";
