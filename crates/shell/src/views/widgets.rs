//! The panels that open above the smaller islands.
use super::bar::*;
use crate::state::*;
use crate::ui::*;
use smooth_core::config::{Count, Island, Seat};
use smooth_core::date::{span, Date, DAY};
use smooth_core::i18n::{capital, plural, tr, weekday, weekday_short};
use smooth_core::usage::{seats, Plan, Window};
use smooth_core::{rect, Rect};
use smooth_platform::media::{Button, Cmd, Player};
use smooth_platform::wins::Win;

const PAD: f32 = 18.0;
const TOP: usize = 6;
const TRANSPORT: f32 = 44.0;
/// A download on its way, and one that is here.
const LOADING: f32 = 62.0;
const LOADED: f32 = 46.0;
/// The name of a group and the space below it.
const NAME: f32 = 46.0;
/// One window among those of an app.
pub const PREVIEW: (f32, f32) = (230.0, 170.0);

pub fn size(st: &State, ctx: Ctx, w: &What) -> (f32, f32) {
    let max = ctx.h - 90.0;
    match w {
        What::Weather => (400.0, 376.0),
        What::Windows(id) => {
            let list = st.windows_on(id, ctx.monitor);
            let cols = list.len().clamp(1, 4) as f32;
            let keys = if preview_player(st, id).is_some() { TRANSPORT } else { 0.0 };
            let rows: f32 = rows_of(st, &list, max - 20.0 - keys).iter().map(|r| r.0 + r.1 as f32 * TAB).sum();
            (cols * 236.0 + 20.0, (rows + 20.0 + keys).min(max))
        }
        What::Group(id) => {
            let n = st.group(*id).map_or(1, |g| g.apps.len());
            (n.clamp(3, 5) as f32 * 84.0 + 24.0, (n.div_ceil(5) as f32 * 86.0 + 24.0 + NAME).min(max))
        }
        What::Links(p) => {
            let n = st.links(p).len().max(1);
            (n.clamp(3, 5) as f32 * 84.0 + 24.0, (n.div_ceil(5) as f32 * 86.0 + 24.0 + NAME).min(max))
        }
        What::Rename(_) => (340.0, 84.0),
        What::Choose(p) => {
            let n = choices(st, p).len().clamp(3, 10);
            (400.0, (n as f32 * CHOICE + 2.0 * PAD + 30.0 + 26.0 + 48.0).min(max))
        }
        What::Widget(i) => match i {
            Island::Memory | Island::Cpu => (340.0, PAD * 2.0 + 30.0 + 92.0 + 34.0 + TOP as f32 * 38.0),
            Island::Downloads => {
                let rows = st.downloads.len() as f32 * LOADING + st.fetched.len() as f32 * LOADED;
                (380.0, (PAD * 2.0 + 30.0 + rows.max(60.0) + 46.0).min(max))
            }
            Island::Network => (340.0, PAD * 2.0 + 30.0 + 150.0 + 66.0),
            Island::Disk => (330.0, PAD * 2.0 + 34.0 + st.stats.disks.len().max(1) as f32 * 72.0 + 40.0),
            Island::Ai => (404.0, (PAD * 2.0 + 34.0 + if plans(st).next().is_none() { 210.0 } else { plans_height(st) - 10.0 }).min(max).min(620.0)),
            Island::Github => (400.0, 260.0),
            Island::ScreenTime => (350.0, PAD * 2.0 + 40.0 + 60.0 + 118.0 + 8.0 + 6.0 * 38.0),
            Island::Wallpaper => (440.0, 460.0f32.min(max)),
            Island::Spaces => (400.0, (PAD * 2.0 + 30.0 + if st.spaces.is_empty() { 92.0 } else { st.spaces.len() as f32 * SPACE } + 48.0).min(max)),
            Island::Apps | Island::Files => {
                let shown = if *i == Island::Files { ctx.files } else { ctx.apps };
                let n = st.buttons_on(*i, ctx.monitor).len().saturating_sub(shown).max(1);
                (n.min(5) as f32 * 84.0 + 24.0, (n.div_ceil(5) as f32 * 86.0 + 24.0).min(max))
            }
            _ => (300.0, 200.0),
        },
        _ => (300.0, 200.0),
    }
}

fn title(ui: &mut Ui, a: &mut Rect, s: &str, right: &str) {
    let mut h = a.cut_top(24.0);
    a.cut_top(6.0);
    let w = ui.p.measure(right, 12.5, 400) + 4.0;
    ui.right(right, h.cut_right(w), 12.5, 400, ui.c.dim);
    ui.text(s, h, 15.0, 600, ui.c.text);
}

pub fn draw(ui: &mut Ui, w: &What) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let i = match w {
        What::Weather => return weather(ui, a),
        What::Windows(id) => return app_windows(ui, id),
        What::Group(id) => {
            let Some(g) = st.group(*id) else { return };
            let a = ui.p.area();
            ui.field(rect(12.0, 12.0, a.w - 24.0, 34.0), Field::Group(*id), tr("Name of the group"), Some(g::EDIT), 13.0);
            for (n, app) in st.arranged(&g.apps).iter().enumerate() {
                tile(ui, n, NAME, app, true);
            }
            return;
        }
        What::Links(p) => {
            let a = ui.p.area();
            let mut h = rect(12.0, 12.0, a.w - 24.0, 34.0);
            ui.icon_button(h.cut_right(34.0).center(32.0, 32.0), g::EDIT, tr("Choose what it shows"), Act::Open(What::Choose(p.clone())));
            h.cut_right(6.0);
            let name = tr("Open {}").replace("{}", &st.app_name(p));
            ui.p.fill(h, 14.0, c.well);
            ui.spot(h, &name, 14.0, Act::Launch(p.clone()));
            let mut r = h.inset(12.0, 0.0);
            ui.p.icon(g::FOLDER, r.cut_left(16.0), 14.0, c.dim);
            r.cut_left(10.0);
            ui.text(&name, r, 13.0, 400, c.text);
            for (n, path) in st.arranged(st.links(p)).iter().enumerate() {
                let draw = match st.icon(st.cfg.bar.icons.get(path).map_or(path, |i| i)) {
                    _ if st.gone.contains(path) => Drawn::Missing,
                    Some(b) => Drawn::Icon(b, 1.0),
                    None => Drawn::Letter(st.link_name(path)),
                };
                place(ui, n, NAME, &st.link_name(path), Act::Launch(path.clone()), Menu::Link(p.clone(), path.clone()), draw, Some(path));
            }
            return;
        }
        What::Rename(id) => {
            let a = ui.p.area();
            ui.field(rect(12.0, 12.0, a.w - 24.0, 34.0), Field::Rename, tr("Its name"), Some(g::EDIT), 13.0);
            let hint = tr("Enter keeps it. Empty brings back “{}”.").replace("{}", &st.given_name(id));
            ui.text(&hint, rect(24.0, 52.0, a.w - 48.0, 20.0), 12.0, 400, c.dim);
            return;
        }
        What::Choose(p) => {
            title(ui, &mut a, &st.app_name(p), "");
            ui.text(tr("Tick what its panel should show. The rest stays in the folder."), a.cut_top(26.0), 12.5, 400, c.dim);
            let foot = a.cut_bottom(36.0);
            a.cut_bottom(12.0);
            let done = if st.links(p).is_empty() { Act::Close } else { Act::Open(What::Links(p.clone())) };
            ui.button(foot, None, tr("Done"), Kind::Primary, done);
            let v = choices(st, p);
            if v.is_empty() {
                let text = if st.inside.is_some() { tr("This folder is empty") } else { tr("One moment…") };
                ui.center(text, a, 13.0, 400, c.dim);
            } else {
                ui.out.body = Some((a, v.len() as f32 * CHOICE));
            }
            return;
        }
        What::Carried(h) => {
            if let Some(w) = st.wins.iter().find(|w| w.hwnd == *h) {
                preview(ui, w, ui.p.area(), false, None, None);
            }
            return;
        }
        What::Widget(i) => *i,
        _ => return,
    };
    match i {
        Island::Downloads => downloads(ui, a),
        Island::Memory => {
            let s = &st.stats;
            let v = if s.mem_total > 0 { s.mem_used as f32 / s.mem_total as f32 } else { 0.0 };
            title(ui, &mut a, tr("Memory"), &format!("{} / {}", bytes(s.mem_used), bytes(s.mem_total)));
            big(ui, &mut a, v, tr("in use"));
            top(ui, a, true);
        }
        Island::Cpu => {
            title(ui, &mut a, tr("Processor"), "");
            let mut r = a.cut_top(80.0);
            a.cut_top(12.0);
            ui.card(r);
            r = r.inset(14.0, 12.0);
            ui.text(&percent(st.stats.cpu), r.cut_left(86.0), 26.0, 600, c.text);
            let mut h: Vec<f32> = st.cpu.iter().copied().collect();
            while h.len() < 60 {
                h.insert(0, 0.0);
            }
            ui.p.chart(r, &h, 2.0, load_color(&c, st.stats.cpu), true);
            top(ui, a, false);
        }
        Island::Network => {
            title(ui, &mut a, tr("Network"), if st.net.name.is_empty() { tr("Not connected") } else { &st.net.name });
            let r = a.cut_top(138.0);
            a.cut_top(12.0);
            ui.card(r);
            let peak = st.traffic.iter().flat_map(|t| [t.0, t.1]).fold(64.0 * 1024.0, f32::max);
            for (k, col) in [(0, c.accent), (1, c.good)] {
                let mut h: Vec<f32> = st.traffic.iter().map(|t| if k == 0 { t.0 } else { t.1 } / peak).collect();
                while h.len() < 60 {
                    h.insert(0, 0.0);
                }
                ui.p.chart(r.inset(12.0, 16.0), &h, 2.0, col, k == 0);
            }
            ui.right(&speed(peak as f64), rect(r.x, r.y + 5.0, r.w - 10.0, 14.0), 10.5, 400, c.faint);
            for (r, (l, v, col)) in a.columns(2, 10.0).into_iter().zip([(tr("Download"), st.stats.down, c.accent), (tr("Upload"), st.stats.up, c.good)]) {
                ui.card(r);
                ui.p.circle(r.x + 17.0, r.y + 21.0, 4.0, col);
                ui.text(l, rect(r.x + 28.0, r.y + 11.0, r.w - 34.0, 18.0), 12.0, 400, c.dim);
                ui.text(&speed(v), rect(r.x + 14.0, r.y + 31.0, r.w - 20.0, 22.0), 15.0, 600, c.text);
            }
        }
        Island::Disk => {
            title(ui, &mut a, tr("Disks"), "");
            a.cut_top(4.0);
            for d in &st.stats.disks {
                let r = a.cut_top(72.0).inset(0.0, 4.0);
                ui.card(r);
                let mut q = r.inset(14.0, 11.0);
                let name = if d.label.is_empty() { format!("{} {}:", tr("Disk"), d.letter) } else { format!("{} ({}:)", d.label, d.letter) };
                let mut t = q.cut_top(20.0);
                ui.right(&format!("{} {} · {} {}", percent(d.busy), tr("active"), bytes(d.free), tr("free")), t.cut_right(180.0), 12.0, 400, c.dim);
                ui.text(&name, t, 13.0, 600, c.text);
                let b = rect(q.x, q.bottom() - 10.0, q.w, 7.0);
                let v = 1.0 - d.free as f32 / d.total.max(1) as f32;
                ui.p.fill(b, 3.5, c.track);
                ui.p.fill(rect(b.x, b.y, (b.w * v).max(7.0), b.h), 3.5, load_color(&c, v));
                ui.spot(r, &name, 16.0, Act::Url(format!("{}:\\", d.letter)));
            }
            a.cut_top(6.0);
            ui.button(a.cut_top(34.0), None, tr("Free up space"), Kind::Normal, Act::Url("ms-settings:storagesense".into()));
        }
        Island::Ai => limits(ui, a),
        Island::Github => github(ui, a),
        Island::ScreenTime => screen(ui, a),
        Island::Spaces => {
            title(ui, &mut a, tr("Workspaces"), "");
            let mut foot = a.cut_bottom(36.0);
            a.cut_bottom(12.0);
            let w = ui.p.measure(tr("Save"), 13.0, 600) + 32.0;
            ui.button(foot.cut_right(w), None, tr("Save"), Kind::Primary, Act::Submit(Field::Space));
            foot.cut_right(8.0);
            ui.field(foot, Field::Space, tr("Name for the windows that are open now"), Some(g::ADD), 13.0);
            if st.spaces.is_empty() {
                return ui.empty(a, g::SPACES, tr("No workspaces yet"), tr("Arrange your windows, then give them a name"));
            }
            ui.out.body = Some((a, st.spaces.len() as f32 * SPACE));
        }
        Island::Wallpaper => {
            title(ui, &mut a, tr("Wallpaper"), "");
            a.cut_top(4.0);
            let foot = a.cut_bottom(34.0);
            a.cut_bottom(10.0);
            ui.button(foot, None, tr("Personalisation"), Kind::Normal, Act::Url("ms-settings:personalization-background".into()));
            ui.out.body = Some((a, st.wallpapers.len().div_ceil(3) as f32 * 88.0));
        }
        Island::Apps | Island::Files => {
            let file = i == Island::Files;
            let tasks = st.buttons_on(i, ui.ctx.monitor);
            let rest = &tasks[if file { ui.ctx.files } else { ui.ctx.apps }.min(tasks.len())..];
            for (n, t) in rest.iter().enumerate() {
                tile(ui, n, 0.0, &t.id, false);
            }
        }
        _ => {}
    }
}

const SPACE: f32 = 54.0;
fn spaces(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    for s in &st.spaces {
        let r = a.cut_top(SPACE).inset(0.0, 3.0);
        ui.card(r);
        let label = tr("Open {}").replace("{}", &s.name);
        ui.spot(r, &label, 14.0, Act::OpenSpace(s.id));
        let mut q = r.inset(12.0, 0.0);
        let sure = st.space_sure == Some(s.id);
        if sure {
            let w = ui.p.measure(tr("Delete"), 12.0, 600) + 20.0;
            let b = q.cut_right(w).center(w, 28.0);
            ui.p.fill(b, 12.0, c.bad.alpha(0.2));
            ui.center(tr("Delete"), b, 12.0, 600, c.bad);
            ui.spot(b, tr("Delete"), 12.0, Act::DropSpace(s.id));
        } else {
            ui.icon_small(q.cut_right(26.0).center(24.0, 24.0), g::DELETE, tr("Delete"), Act::DropSpace(s.id));
            ui.icon_small(q.cut_right(26.0).center(24.0, 24.0), g::SYNC, tr("Keep the windows as they are now"), Act::KeepSpace(s.name.clone())).tip =
                Some(tr("Keep the windows as they are now").into());
        }
        q.cut_right(8.0);
        // Each app once.
        let mut apps: Vec<&String> = vec![];
        for w in &s.windows {
            if !apps.contains(&&w.app) {
                apps.push(&w.app);
            }
        }
        for app in apps.iter().take(5).rev() {
            ui.picture(&IconRef::App(app.to_string()), q.cut_right(25.0).center(21.0, 21.0));
        }
        q.cut_right(8.0);
        ui.text(&s.name, rect(q.x, q.y + 6.0, q.w, 20.0), 13.5, 600, c.text);
        ui.text(&plural(s.windows.len() as u64, "window", "windows", ["okno", "okna", "okien"]), rect(q.x, q.y + 25.0, q.w, 16.0), 11.5, 400, c.dim);
    }
}

const CHOICE: f32 = 36.0;
/// What one can choose for the panel of a folder: what comes from elsewhere first, then all that is in it.
fn choices(st: &State, pin: &str) -> Vec<(String, bool)> {
    let inside = st.inside.as_ref().filter(|i| i.0 == pin).map_or(&[][..], |i| &i.1);
    let there = |p: &String| inside.iter().any(|i| smooth_core::folders::same(&i.0, p));
    let apart = st.links(pin).iter().filter(|p| !there(p)).map(|p| (p.clone(), st.folders.contains(p)));
    apart.chain(inside.iter().cloned()).collect()
}
fn choose(ui: &mut Ui, pin: &str) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    for (path, folder) in choices(st, pin) {
        let mut r = a.cut_top(CHOICE);
        let hit = rect(r.x, r.y + 1.0, r.w, CHOICE - 2.0);
        let on = st.links(pin).iter().any(|l| smooth_core::folders::same(l, &path));
        let name = if folder { smooth_core::folders::name(&path).to_string() } else { smooth_platform::util::file_stem(&path) };
        ui.spot(hit, &name, 10.0, Act::Link(pin.into(), path.clone())).role = Role::Toggle(on);
        r.cut_left(8.0);
        let b = r.cut_left(20.0).center(18.0, 18.0);
        if on {
            ui.p.fill(b, 6.0, c.accent);
            ui.p.icon(g::CHECK, b, 11.0, c.on_accent);
        } else {
            ui.p.stroke(b, 6.0, 1.6, c.faint);
        }
        r.cut_left(10.0);
        let pic = r.cut_left(22.0).center(22.0, 22.0);
        // Only those in sight are asked for.
        if ui.p.sees(hit) {
            match st.icon(&path) {
                Some(b) => ui.p.image_fit(&b, pic, 1.0),
                None => ui.p.icon(if folder { g::FOLDER } else { g::FILE }, pic, 15.0, c.dim),
            }
        }
        r.cut_left(10.0);
        ui.text(&name, r, 13.0, 400, c.text);
    }
}

/// An app or a group in a panel, five in a row.
fn tile(ui: &mut Ui, n: usize, top: f32, id: &str, moves: bool) {
    let (st, c) = (ui.st, ui.c);
    let (name, act, menu, draw) = button(st, id);
    let r = place(ui, n, top, &name, act, menu, draw, moves.then_some(id));
    let pic = rect(r.cx() - 18.0, r.y + 12.0, 36.0, 36.0);
    if let Some(b) = st.count(id, ui.ctx.monitor).filter(|_| smooth_core::groups::find(&st.cfg.bar.groups, id).is_none()) {
        match ui.out.sprites.last_mut().filter(|s| moves && s.key == tile_key(id)) {
            Some(s) => s.badge = Some(b),
            None => b.draw(ui.p, b.place(pic)),
        }
    }
    ui.out.sprites.extend(ring_around(st, id, pic, c.accent, false, false));
    let apps = smooth_core::groups::members(&st.cfg.bar.groups, id);
    let open: Vec<_> = st.tasks.iter().filter(|t| apps.contains(&t.id) && !t.windows.is_empty()).collect();
    if !open.is_empty() {
        let col = if open.iter().any(|t| st.alert(t)) { c.warn } else { c.accent };
        ui.p.fill(rect(r.cx() - 3.0, r.y + 51.0, 6.0, 3.0), 1.5, col);
    }
}

/// What the picture of something in a group goes by.
pub fn tile_key(id: &str) -> String {
    format!("tile:{id}")
}
/// `moves`: it can be dragged to another place, and is known by this.
#[allow(clippy::too_many_arguments)]
fn place(ui: &mut Ui, n: usize, top: f32, name: &str, act: Act, menu: Menu, draw: Drawn, moves: Option<&str>) -> Rect {
    let c = ui.c;
    let r = rect(12.0 + (n % 5) as f32 * 84.0, 12.0 + top + (n / 5) as f32 * 86.0, 84.0, 86.0).inset(2.0, 2.0);
    let s = ui.spot(r, name, 14.0, act);
    s.alt = Act::Open(What::Menu(menu));
    let pic = rect(r.cx() - 18.0, r.y + 12.0, 36.0, 36.0);
    match moves {
        Some(id) => {
            s.drag = Some(id.into());
            s.pic = Some(tile_key(id));
            ui.out.sprites.push(Sprite { key: tile_key(id), r: pic, draw, badge: None, magnify: false, file: false });
        }
        None => draw_sprite(ui.p, &c, &draw, pic),
    }
    ui.center(name, rect(r.x + 4.0, r.bottom() - 26.0, r.w - 8.0, 18.0), 11.5, 400, c.text);
    r
}

fn big(ui: &mut Ui, a: &mut Rect, v: f32, what: &str) {
    let c = ui.c;
    let r = a.cut_top(80.0);
    a.cut_top(12.0);
    ui.card(r);
    let mut q = r.inset(16.0, 0.0);
    let ring = q.cut_left(56.0);
    ui.p.ring(ring.cx(), ring.cy(), 24.0, 6.0, v, load_color(&c, v), c.track);
    q.cut_left(16.0);
    ui.text(&percent(v), rect(q.x, q.cy() - 25.0, q.w, 32.0), 26.0, 600, c.text);
    ui.text(what, rect(q.x, q.cy() + 7.0, q.w, 18.0), 12.5, 400, c.dim);
}

/// Small loads with a digit after the point, or everything would be 0%.
fn share(v: f32) -> String {
    let p = v * 100.0;
    let s = if p < 9.95 { format!("{p:.1}%") } else { format!("{p:.0}%") };
    smooth_core::i18n::decimal(s)
}
fn top(ui: &mut Ui, mut a: Rect, memory: bool) {
    let (st, c) = (ui.st, ui.c);
    ui.text(if memory { tr("Takes the most memory") } else { tr("Works the hardest") }, a.cut_top(28.0), 12.5, 600, c.dim);
    a.cut_top(6.0);
    for p in st.top.iter().take(TOP) {
        let mut r = a.cut_top(38.0);
        ui.picture(&IconRef::App(p.exe.clone()), r.cut_left(26.0).center(24.0, 24.0));
        r.cut_left(10.0);
        ui.right(&if memory { bytes(p.memory) } else { share(p.cpu) }, r.cut_right(74.0), 12.5, 600, c.text);
        ui.text(&st.app_name(&p.exe), r, 13.0, 400, c.text);
    }
}

fn downloads(ui: &mut Ui, mut a: Rect) {
    use smooth_core::downloads::{left, share};
    let (st, c) = (ui.st, ui.c);
    title(ui, &mut a, tr("Downloads"), "");
    if let Some(dir) = smooth_platform::apps::known_dir(&windows::Win32::UI::Shell::FOLDERID_Downloads) {
        ui.button(a.cut_bottom(34.0), Some(g::FOLDER), tr("Open the folder"), Kind::Normal, Act::Url(dir.to_string_lossy().into_owned()));
    }
    a.cut_bottom(12.0);
    if st.downloads.is_empty() && st.fetched.is_empty() {
        return ui.center(tr("Nothing is being downloaded"), a, 13.0, 400, c.dim);
    }
    for d in &st.downloads {
        if a.h < LOADING {
            return;
        }
        let r = a.cut_top(LOADING);
        let v = share(d.done, d.total);
        ui.right(&v.map_or(String::new(), percent), rect(r.right() - 50.0, r.y + 4.0, 50.0, 20.0), 12.5, 600, c.text);
        ui.text(download_name(d), rect(r.x, r.y + 4.0, r.w - 58.0, 20.0), 13.0, 600, c.text);
        let line = rect(r.x, r.y + 29.0, r.w, 5.0);
        ui.p.fill(line, 2.5, c.track);
        if let Some(v) = v {
            ui.p.fill(rect(line.x, line.y, (line.w * v).max(5.0), line.h), 2.5, c.accent);
        }
        let mut facts = vec![d.total.map_or(bytes(d.done), |t| format!("{} / {}", bytes(d.done), bytes(t)))];
        facts.push(if d.speed > 0.0 { speed(d.speed) } else { tr("Waiting").into() });
        facts.extend(left(d.done, d.total, d.speed).map(|s| tr("{} to go").replace("{}", &span(s))));
        ui.text(&facts.join(" · "), rect(r.x, r.y + 38.0, r.w, 18.0), 12.0, 400, c.dim);
    }
    for f in &st.fetched {
        if a.h < LOADED {
            return;
        }
        let mut r = a.cut_top(LOADED);
        ui.icon_button(r.cut_right(36.0).center(32.0, 32.0), g::FOLDER, tr("Show in folder"), Act::Reveal(f.path.clone())).tip = Some(tr("Show in folder").into());
        let name = smooth_core::folders::name(&f.path);
        ui.spot(r.inset(-6.0, 2.0), name, 12.0, Act::Fetched(f.path.clone()));
        ui.picture(&IconRef::File(f.path.clone()), r.cut_left(28.0).center(26.0, 26.0));
        r.cut_left(10.0);
        ui.text(name, rect(r.x, r.y + 5.0, r.w - 6.0, 19.0), 13.0, 400, c.text);
        ui.text(&bytes(f.bytes), rect(r.x, r.y + 24.0, r.w, 16.0), 11.5, 400, c.dim);
    }
}

fn weather(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let Some(w) = &st.weather else { return };
    let town = st.cfg.weather.town.as_ref().map_or("", |t| t.name.as_str());
    let mut h = a.cut_top(64.0);
    ui.p.text(sky_glyph(w.sky, w.day), h.cut_left(60.0), Ui::style(42.0, 400, c.text, smooth_compose::Align::Left));
    h.cut_left(8.0);
    ui.text(&degrees(st, w.temp), h.cut_left(84.0), 38.0, 600, c.text);
    ui.right(town, rect(h.x, h.y + 10.0, h.w, 22.0), 15.0, 600, c.text);
    ui.right(sky_name(w.sky), rect(h.x, h.y + 32.0, h.w, 18.0), 12.5, 400, c.dim);
    a.cut_top(8.0);
    let row = a.cut_top(24.0).columns(3, 4.0);
    for (r, (l, v)) in row.into_iter().zip([(tr("Feels like"), degrees(st, w.feels)), (tr("Wind"), format!("{:.0} km/h", w.wind)), (tr("Humidity"), format!("{:.0}%", w.humidity))]) {
        let lw = ui.p.measure(l, 12.0, 400) + 5.0;
        ui.text(l, r, 12.0, 400, c.faint);
        ui.text(&v, rect(r.x + lw, r.y, r.w - lw, r.h), 12.0, 600, c.dim);
    }
    a.cut_top(10.0);
    let hours = a.cut_top(92.0);
    ui.card(hours);
    for (r, (h, t, s, rain)) in hours.inset(8.0, 8.0).columns(7, 0.0).into_iter().zip(w.hours.iter().step_by(2)) {
        ui.center(&st.clock(*h as i64 * 60), rect(r.x, r.y, r.w, 16.0), 10.8, 400, c.faint);
        ui.p.text(sky_glyph(*s, (6..21).contains(h)), rect(r.x, r.y + 18.0, r.w, 24.0), Ui::style(17.0, 400, c.text, smooth_compose::Align::Center));
        ui.center(&degrees(st, *t), rect(r.x, r.y + 43.0, r.w, 18.0), 13.0, 600, c.text);
        ui.center(&if *rain >= 10.0 { format!("{rain:.0}%") } else { String::new() }, rect(r.x, r.y + 61.0, r.w, 14.0), 10.5, 400, c.accent);
    }
    a.cut_top(10.0);
    let (lo, hi) = w.days.iter().take(5).fold((f32::MAX, f32::MIN), |m, d| (m.0.min(d.1), m.1.max(d.2)));
    for (n, (d, l, h, s)) in w.days.iter().take(5).enumerate() {
        let mut r = a.cut_top(27.0);
        let name = if n == 0 { tr("Today").to_string() } else { capital(weekday(d.weekday())) };
        ui.text(&name, r.cut_left(108.0), 13.0, 400, c.text);
        ui.p.text(sky_glyph(*s, true), r.cut_left(34.0), Ui::style(15.0, 400, c.text, smooth_compose::Align::Center));
        ui.right(&degrees(st, *l), r.cut_left(38.0), 12.5, 400, c.dim);
        ui.right(&degrees(st, *h), r.cut_right(36.0), 12.5, 600, c.text);
        let b = rect(r.x + 10.0, r.cy() - 2.5, r.w - 14.0, 5.0);
        let k = (hi - lo).max(1.0);
        ui.p.fill(b, 2.5, c.track);
        ui.p.fill_gradient(rect(b.x + b.w * (l - lo) / k, b.y, (b.w * (h - l) / k).max(5.0), 5.0), 2.5, &[(0.0, c.accent), (1.0, c.warn)], true);
    }
}
pub fn sky_name(s: smooth_core::feeds::Sky) -> &'static str {
    use smooth_core::feeds::Sky::*;
    match s {
        Clear => tr("Clear"),
        Partly => tr("Partly cloudy"),
        Cloudy => tr("Cloudy"),
        Fog => tr("Fog"),
        Rain => tr("Rain"),
        Snow => tr("Snow"),
        Storm => tr("Storm"),
    }
}

/// What a limit is on, in words.
pub fn window_name(w: &Window) -> String {
    match w.length / DAY {
        _ if !w.label.is_empty() => &w.label,
        _ if w.length == 0 => tr("Limit"),
        0 | 1 => tr("Session"),
        2..=10 => tr("Week"),
        _ => tr("Month"),
    }
    .to_string()
}
/// The accounts of the panel.
fn plans(st: &State) -> impl Iterator<Item = &Plan> {
    st.accounts.iter().zip(seats(&st.cfg.ai, &st.accounts)).filter(|x| x.1 != Seat::Hidden).map(|x| x.0)
}
const HEAD: f32 = 30.0;
const LIMIT: f32 = 44.0;
const LINE: f32 = 20.0;
/// The worst that is about to happen to an account.
fn trouble(p: &Plan, now: i64) -> Option<String> {
    let soon = p.windows.iter().filter(|w| w.used < 99.5).filter_map(|w| Some((w.runs_out(now)?, w)));
    soon.min_by_key(|s| s.0).map(|(s, w)| format!("{}: {} {}", window_name(w), tr("at this pace runs out in"), span(s)))
}
fn plan_height(p: &Plan, now: i64) -> f32 {
    let lines = trouble(p, now).is_some() as u8 + (p.spare > 0) as u8;
    26.0 + HEAD + p.windows.len() as f32 * LIMIT + lines as f32 * LINE + 10.0
}
fn plans_height(st: &State) -> f32 {
    plans(st).map(|p| plan_height(p, utc(st))).sum()
}

fn limits(ui: &mut Ui, mut a: Rect) {
    let st = ui.st;
    let gear = rect(a.right() - 26.0, a.y - 3.0, 30.0, 30.0);
    let what = if st.cfg.ai.count == Count::Left { tr("what is left") } else { tr("what is used") };
    let w = ui.p.measure(tr("AI limits"), 15.0, 600) + 9.0;
    ui.text(what, rect(a.x + w, a.y + 1.0, a.w - w - 30.0, 24.0), 12.5, 400, ui.c.faint);
    title(ui, &mut a, tr("AI limits"), "");
    ui.icon_button(gear, g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::Ai)));
    a.cut_top(4.0);
    if plans(st).next().is_none() {
        let foot = a.cut_bottom(36.0);
        ui.empty(a, g::BOLT, tr("No numbers yet"), tr("Choose where they should come from"));
        ui.button(foot, None, tr("Choose sources"), Kind::Normal, Act::Open(What::Settings(Page::Ai)));
        return;
    }
    ui.out.body = Some((a, plans_height(st)));
}
fn plan(ui: &mut Ui, r: Rect, p: &Plan) {
    let (st, c, now) = (ui.st, ui.c, utc(ui.st));
    ui.card(r);
    let mut q = r.inset(15.0, 13.0);
    let mut h = q.cut_top(HEAD).inset(0.0, 1.0);
    h.h = 22.0;
    // The program of that service lends its icon, if it is here.
    let app = st.apps.iter().find(|a| a.name.eq_ignore_ascii_case(&p.maker)).or_else(|| st.apps.iter().find(|a| a.name.starts_with(&p.maker)));
    let icon = h.cut_left(22.0);
    match app {
        Some(a) => ui.picture(&IconRef::App(a.id.clone()), icon),
        None => letter(ui.p, &c, &p.maker, icon),
    }
    h.cut_left(9.0);
    if now - p.seen > 1800 {
        let old = format!("{} {}", tr("Last seen"), span(now - p.seen));
        let w = ui.p.measure(&old, 11.5, 400) + 4.0;
        ui.right(&old, h.cut_right(w), 11.5, 400, c.faint);
    }
    let w = ui.p.measure(&p.name, 14.0, 600).min(h.w) + 7.0;
    ui.text(&p.name, h.cut_left(w), 14.0, 600, c.text);
    if p.name != p.maker {
        ui.text(&p.maker, h, 12.0, 400, c.faint);
    }
    for w in &p.windows {
        let mut l = q.cut_top(LIMIT);
        let w = w.current(now);
        let v = w.used / 100.0;
        let shown = st.cfg.ai.shown(v);
        let mut t = l.cut_top(20.0);
        ui.right(&percent(shown), t.cut_right(42.0), 13.0, 600, if v > 0.8 { load_color(&c, v) } else { c.text });
        let left = w.resets_at - now;
        let when = match left {
            _ if w.resets_at == 0 => String::new(),
            1.. => format!("{} {}", tr("resets in"), span(left)),
            _ => tr("just reset").into(),
        };
        let long = ui.p.measure(&when, 12.0, 400) + 6.0;
        ui.right(&when, t.cut_right(long), 12.0, 400, c.faint);
        ui.text(&window_name(&w), t, 13.0, 400, c.dim);
        let bar = rect(l.x, l.y + 5.0, l.w, 7.0);
        ui.p.fill(bar, 3.5, load_track(&c, v));
        if shown > 0.0 {
            ui.p.fill(rect(bar.x, bar.y, (bar.w * shown.min(1.0)).max(7.0), 7.0), 3.5, load_color(&c, v));
        }
        // Where an even pace would be by now.
        if let Some(g) = w.gone(now) {
            let x = bar.x + bar.w * st.cfg.ai.shown(g);
            ui.p.fill(rect(x.clamp(bar.x + 1.0, bar.right() - 3.0), bar.y - 2.0, 2.0, 11.0), 1.0, c.text.alpha(0.55));
        }
    }
    if let Some(t) = trouble(p, now) {
        ui.text(&t, q.cut_top(LINE), 12.0, 400, c.warn);
    }
    if p.spare > 0 {
        ui.text(
            &plural(p.spare as u64, "reset left to use", "resets left to use", ["reset do wykorzystania", "resety do wykorzystania", "resetów do wykorzystania"]),
            q.cut_top(LINE),
            12.0,
            400,
            c.dim,
        );
    }
}

fn github(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let user = &st.cfg.feeds.github;
    title(ui, &mut a, "GitHub", user);
    if user.is_empty() || st.github.is_empty() {
        ui.empty(rect(a.x, a.y, a.w, a.h - 46.0), g::CODE, if user.is_empty() { tr("Whose contributions?") } else { tr("Nothing to show yet") }, tr("Enter a user name in settings"));
        ui.button(a.cut_bottom(36.0), None, tr("Open settings"), Kind::Normal, Act::Open(What::Settings(Page::Feeds)));
        return;
    }
    let today = st.today();
    let sum = |n: i64| st.github.iter().filter(|d| d.0 > today.add(-n) && d.0 <= today).map(|d| d.2 as u64).sum::<u64>();
    let row = a.cut_top(56.0).columns(3, 8.0);
    for (r, (l, v)) in row.into_iter().zip([(tr("Today"), sum(1)), (tr("Week"), sum(7)), (tr("Streak"), streak(st, today))]) {
        ui.card(r);
        ui.text(&v.to_string(), rect(r.x + 13.0, r.y + 7.0, r.w - 20.0, 24.0), 18.0, 600, c.text);
        ui.text(l, rect(r.x + 13.0, r.y + 31.0, r.w - 20.0, 16.0), 11.5, 400, c.dim);
    }
    a.cut_top(12.0);
    let weeks = 24;
    let first = today.week_start(st.cfg.general.week_starts_monday).add(-(weeks - 1) * 7);
    let cell = (a.w + 3.0) / weeks as f32;
    for d in &st.github {
        let n = d.0.days() - first.days();
        if n >= 0 && d.0 <= today {
            ui.p.fill(rect(a.x + (n / 7) as f32 * cell, a.y + (n % 7) as f32 * cell, cell - 3.0, cell - 3.0), 3.4, level_color(&c, d.1));
        }
    }
    let area = rect(a.x, a.y, a.w, 7.0 * cell);
    ui.spot(area, tr("Open profile"), 6.0, Act::Url(format!("https://github.com/{user}"))).glow = None;
}
fn streak(st: &State, today: Date) -> u64 {
    let n = |d: Date| st.github.iter().find(|x| x.0 == d).map_or(0, |x| x.2);
    // Today does not break the streak until it is over.
    let start = if n(today) > 0 { 0 } else { 1 };
    (start..400i64).take_while(|i| n(today.add(-i)) > 0).count() as u64
}

fn screen(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let today = st.today();
    let day = today.add(st.screen_day);
    let mut h = a.cut_top(34.0);
    a.cut_top(6.0);
    if st.screen_day < 0 {
        ui.icon_button(h.cut_right(30.0).center(28.0, 28.0), g::RIGHT, tr("Next day"), Act::ScreenDay(st.screen_day + 1));
    } else {
        h.cut_right(30.0);
    }
    ui.icon_button(h.cut_right(30.0).center(28.0, 28.0), g::LEFT, tr("Previous day"), Act::ScreenDay(st.screen_day - 1));
    let name = match st.screen_day {
        0 => tr("Today").to_string(),
        -1 => tr("Yesterday").to_string(),
        _ => smooth_core::i18n::long_date(day),
    };
    ui.text(tr("Screen time"), h, 15.0, 600, c.text);
    let mut t = a.cut_top(60.0);
    ui.text(&span(st.screen.total(day)), rect(t.x, t.y, t.w, 34.0), 28.0, 600, c.text);
    ui.text(&name, rect(t.x, t.y + 35.0, t.w, 18.0), 12.5, 400, c.dim);
    t = a.cut_top(118.0);
    a.cut_top(8.0);
    let first = day.week_start(st.cfg.general.week_starts_monday);
    let week: Vec<_> = (0..7).map(|i| first.add(i)).collect();
    let max = week.iter().map(|d| st.screen.total(*d)).max().unwrap_or(0).max(3600) as f32;
    for (d, r) in week.into_iter().zip(t.columns(7, 8.0)) {
        let v = st.screen.total(d) as f32 / max;
        let bar = rect(r.x + 4.0, r.y, r.w - 8.0, r.h - 24.0);
        ui.p.fill(bar, 8.0, c.card);
        let q = rect(bar.x, bar.bottom() - (bar.h * v).max(if v > 0.0 { 8.0 } else { 0.0 }), bar.w, (bar.h * v).max(8.0));
        if v > 0.0 {
            ui.p.fill(q, 8.0, if d == day { c.accent } else { c.accent.alpha(0.38) });
        }
        ui.center(
            weekday_short(d.weekday()).trim_end_matches('.'),
            rect(r.x - 4.0, r.bottom() - 19.0, r.w + 8.0, 16.0),
            11.0,
            if d == day { 600 } else { 400 },
            if d == day { c.text } else { c.faint },
        );
        if d <= today {
            ui.spot(r, &format!("{}: {}", weekday(d.weekday()), span(st.screen.total(d))), 9.0, Act::ScreenDay(d.days() - today.days())).role = Role::Radio(d == day);
        }
    }
    let top = st.screen.top(day, 6);
    if top.is_empty() {
        ui.text(tr("Nothing recorded that day"), a.cut_top(38.0), 13.0, 400, c.faint);
    }
    for (id, s) in top {
        let mut r = a.cut_top(38.0);
        ui.picture(&IconRef::App(id.clone()), r.cut_left(26.0).center(24.0, 24.0));
        r.cut_left(10.0);
        ui.right(&span(s), r.cut_right(74.0), 12.5, 600, c.text);
        ui.text(&st.app_name(&id), r, 13.0, 400, c.text);
    }
}

/// A preview represents the whole app. Never guess between two sessions or use the current player as a fallback.
fn preview_player<'a>(st: &'a State, id: &str) -> Option<&'a Player> {
    if !st.cfg.home.media || st.players.is_empty() {
        return None;
    }
    let windows = st.wins.iter().filter_map(|w| Some((st.owner.get(&w.hwnd)?.as_str(), w.aumid.as_str(), w.exe.as_str())));
    let mut matches = st.players.iter().filter(|p| smooth_core::tasks::media_owner(&p.app, windows.clone()) == Some(id));
    let p = matches.next()?;
    (matches.next().is_none() && (p.can_prev || p.can_play_pause || p.can_next)).then_some(p)
}

/// A tab below its window.
const TAB: f32 = 27.0;
/// What tells more about a window than its title.
const SAYS: f32 = 16.0;
/// The rows of windows with their tabs: how high the windows are, and how many lines for tabs are below.
fn rows_of(st: &State, list: &[&Win], room: f32) -> Vec<(f32, usize)> {
    let high = 176.0 + if says(st, list) { SAYS } else { 0.0 };
    let rows = list.len().div_ceil(4).max(1);
    let high = high.min(room / rows as f32);
    // One tab is the window.
    let wanted = |v: &[&Win]| v.iter().map(|w| st.tabs(w.hwnd).len()).max().filter(|n| *n > 1).unwrap_or(0);
    let most = ((room / rows as f32 - high) / TAB).max(0.0) as usize;
    if list.is_empty() {
        return vec![(high, 0)];
    }
    list.chunks(4).map(|v| (high, wanted(v).min(most))).collect()
}
/// Whether there is something to tell them apart by.
fn says(st: &State, list: &[&Win]) -> bool {
    list.len() > 1 || list.iter().any(|w| st.tabs(w.hwnd).len() > 1)
}
/// The line below the title of a window.
fn about(st: &State, w: &Win) -> String {
    let place = if w.minimized { Some(tr("Minimised")) } else { (w.hwnd == st.active).then(|| tr("In front")) };
    let n = st.tabs(w.hwnd).len();
    let tabs = (n > 1).then(|| plural(n as u64, "tab", "tabs", ["karta", "karty", "kart"]));
    place.map(String::from).into_iter().chain(tabs).collect::<Vec<_>>().join(" · ")
}
/// The tabs of a window, one below the other. What does not fit stays in the browser.
fn tabs(ui: &mut Ui, w: &Win, r: Rect, most: usize) {
    let (st, c) = (ui.st, ui.c);
    let all = st.tabs(w.hwnd);
    let fits = if all.len() > most { most.saturating_sub(1) } else { all.len() };
    // The one it shows is among them, however far back.
    let on = all.iter().position(|t| t.on).unwrap_or(0);
    let from = (on + 1).saturating_sub(fits);
    let line = |i: usize| rect(r.x, r.y + i as f32 * TAB, r.w, TAB).inset(0.0, 1.0);
    for (i, (n, t)) in all.iter().enumerate().skip(from).take(fits).enumerate() {
        let r = line(i);
        if t.on {
            ui.p.fill(r, 9.0, c.accent.alpha(0.16));
        }
        let name = if t.name.is_empty() { tr("Untitled") } else { &t.name };
        let s = ui.spot(r, name, 9.0, Act::WebTab(w.hwnd, n, t.name.clone()));
        s.role = Role::Radio(t.on);
        s.tip = Some(name.into());
        ui.p.fill(rect(r.x + 10.0, r.cy() - 2.5, 5.0, 5.0), 2.5, if t.on { c.accent } else { c.faint });
        ui.text(name, rect(r.x + 24.0, r.y, r.w - 32.0, r.h), 12.0, if t.on { 600 } else { 400 }, if t.on { c.text } else { c.dim });
    }
    if fits < all.len() && most > 0 {
        let r = line(most - 1);
        let text = tr("{} more").replace("{}", &(all.len() - fits).to_string());
        ui.spot(r, &text, 9.0, Act::Window(w.hwnd));
        ui.text(&text, rect(r.x + 24.0, r.y, r.w - 32.0, r.h), 12.0, 400, c.faint);
    }
}
/// All windows of one app, as live pictures.
fn app_windows(ui: &mut Ui, id: &str) {
    let (st, c) = (ui.st, ui.c);
    let list = st.windows_on(id, ui.ctx.monitor);
    let mut area = ui.p.area();
    let player = preview_player(st, id);
    if let Some(p) = player {
        let keys = area.cut_bottom(TRANSPORT).offset(0.0, -10.0);
        let cmd = |b| Cmd::Preview(p.key, b);
        let toggle = if p.playing { Button::Pause } else { Button::Play };
        super::home::transport_keys(ui, keys, p.playing, p.can_prev.then(|| cmd(Button::Previous)), p.can_play_pause.then(|| cmd(toggle)), p.can_next.then(|| cmd(Button::Next)));
    }
    let more = says(st, &list);
    let mut y = 13.0;
    for (v, (high, below)) in list.chunks(4).zip(rows_of(st, &list, area.h - 20.0)) {
        for (n, w) in v.iter().enumerate() {
            let r = rect(13.0 + n as f32 * 236.0, y, PREVIEW.0, high - 6.0);
            let on = w.hwnd == st.active;
            if on {
                ui.p.fill(r, 15.0, c.accent.alpha(0.18));
            }
            let about = more.then(|| about(st, w));
            let s = ui.spot(r, &w.title, 15.0, Act::Window(w.hwnd));
            s.role = Role::Radio(on);
            s.detail = about.clone().unwrap_or_default();
            preview(ui, w, r, true, player, about.as_deref());
            if st.tabs(w.hwnd).len() > 1 {
                tabs(ui, w, rect(r.x, r.bottom() + 2.0, r.w, below as f32 * TAB), below);
            }
        }
        y += high + below as f32 * TAB;
    }
}
/// The name of a window and what it looks like now. `closes`: with a button for that.
fn preview(ui: &mut Ui, w: &Win, r: Rect, closes: bool, player: Option<&Player>, about: Option<&str>) {
    let mut h = rect(r.x + 10.0, r.y + 4.0, r.w - 14.0, 28.0);
    let x = h.cut_right(26.0);
    if closes {
        ui.icon_button(x.center(24.0, 24.0), g::CLOSE, &format!("{} {}", tr("Close"), w.title), Act::CloseWindow(w.hwnd));
    }
    ui.text(&w.title, h, 12.0, 400, ui.c.text);
    let down = if let Some(t) = about {
        ui.text(t, rect(r.x + 10.0, r.y + 28.0, r.w - 20.0, 14.0), 11.0, 400, ui.c.dim);
        SAYS
    } else {
        0.0
    };
    let shot = rect(r.x + 8.0, r.y + 34.0 + down, r.w - 16.0, r.h - 42.0 - down);
    if shot.h <= 0.0 {
        return;
    }
    ui.p.fill(shot, 9.0, ui.c.card);
    if !w.minimized {
        ui.out.thumbs.push((w.hwnd, shot));
    } else if let Some(id) = ui.st.owner.get(&w.hwnd) {
        if let (Some(p), Some(t), Some(cover)) = (player, &ui.st.track, &ui.st.cover) {
            if shot.h > 24.0 && p.app.eq_ignore_ascii_case(&t.app) {
                let side = (shot.h - 16.0).min(104.0);
                let tint = music_color(ui.st);
                ui.p.fill_gradient(shot, 9.0, &[(0.0, tint.alpha(0.26)), (1.0, tint.alpha(0.08))], true);
                ui.p.image(&cover.1, shot.center(side, side), 10.0, 1.0);
                return;
            }
        }
        ui.picture(&IconRef::App(id.clone()), shot.center(40.0, 40.0));
    }
}

pub fn body(ui: &mut Ui, w: &What) {
    if let What::Choose(p) = w {
        return choose(ui, p);
    }
    if *w == What::Widget(Island::Spaces) {
        return spaces(ui);
    }
    let st = ui.st;
    let mut a = ui.p.area();
    if *w == What::Widget(Island::Ai) {
        let all: Vec<_> = plans(st).cloned().collect();
        for p in &all {
            let r = a.cut_top(plan_height(p, utc(st)));
            plan(ui, rect(r.x, r.y, r.w, r.h - 10.0), p);
        }
        return;
    }
    if *w != What::Widget(Island::Wallpaper) {
        return;
    }
    for row in st.wallpapers.chunks(3) {
        for (p, r) in row.iter().zip(a.cut_top(88.0).columns(3, 8.0)) {
            let r = rect(r.x, r.y, r.w, r.h - 8.0);
            match st.icon(&format!("wall:{p}")) {
                Some(b) => ui.p.image(&b, r, 12.0, 1.0),
                None => ui.p.fill(r, 12.0, ui.c.card),
            }
            let name = smooth_platform::util::file_stem(p);
            ui.spot(r, &name, 12.0, Act::Wallpaper(p.clone()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example() -> State {
        let mut st = State::new(Default::default(), smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, tongue: Default::default(), accent: None });
        st.owner.insert(1, "Player".into());
        st.wins.push(Win { hwnd: 1, title: "Other.exe".into(), aumid: "Player.Id".into(), exe: r"C:\Apps\Player.exe".into(), pid: 1, minimized: false, monitor: 1 });
        for (key, app) in [(1, "Other.exe"), (2, "player.EXE")] {
            st.players.push(Player { key, app: app.into(), playing: key == 1, can_play_pause: true, can_prev: false, can_next: false });
        }
        st
    }

    #[test]
    fn shared_executable_does_not_target_another_profile() {
        let mut st = example();
        st.owner.insert(2, "Work".into());
        st.wins.push(Win { hwnd: 2, aumid: "Work.Id".into(), ..st.wins[0].clone() });
        assert!(preview_player(&st, "Player").is_none());
        assert!(preview_player(&st, "Work").is_none());
        st.players[1].app = "Work.Id".into();
        assert!(preview_player(&st, "Player").is_none());
        assert_eq!(preview_player(&st, "Work").unwrap().key, 2);
    }

    #[test]
    fn preview_targets_the_owner_even_when_paused() {
        let mut st = example();
        assert_eq!(preview_player(&st, "Player").unwrap().key, 2);
        assert!(preview_player(&st, "Unrelated").is_none());
        for name in ["PLAYER.ID", "player", r"C:\Apps\Player.exe"] {
            st.players[1].app = name.into();
            assert_eq!(preview_player(&st, "Player").unwrap().key, 2);
        }
        st.players.pop();
        assert!(preview_player(&st, "Player").is_none());
    }

    #[test]
    fn preview_has_no_controls_for_ambiguous_disabled_or_read_only_sessions() {
        let mut st = example();
        st.players[0].app = "Player.exe".into();
        assert!(preview_player(&st, "Player").is_none());
        st.players.pop();
        st.cfg.home.media = false;
        assert!(preview_player(&st, "Player").is_none());
        st.cfg.home.media = true;
        st.players[0].can_play_pause = false;
        assert!(preview_player(&st, "Player").is_none());
        st.players[0].can_next = true;
        assert!(preview_player(&st, "Player").is_some());
    }

    #[test]
    fn preview_reserves_one_row_per_app_and_respects_screen_height() {
        let mut st = example();
        let mut ctx = Ctx { w: 1366.0, h: 768.0, monitor: 1, apps: 1, files: 0, inside: 0 };
        let what = What::Windows("Player".into());
        let height = size(&st, ctx, &what).1;
        st.cfg.home.media = false;
        assert_eq!(height, size(&st, ctx, &what).1 + TRANSPORT);
        st.cfg.home.media = true;
        ctx.h = 300.0;
        assert_eq!(size(&st, ctx, &what).1, 210.0);
    }
    #[test]
    fn tabs_go_below_their_windows() {
        use smooth_core::tabs::Tab;
        let mut st = example();
        st.cfg.home.media = false;
        let mut ctx = Ctx { w: 1366.0, h: 768.0, monitor: 1, apps: 1, files: 0, inside: 0 };
        let what = What::Windows("Player".into());
        let alone = size(&st, ctx, &what).1;
        let tab = |n: usize| Tab { name: format!("Page {n}"), on: n == 0 };
        st.tabs.insert(1, vec![tab(0)]);
        assert_eq!(size(&st, ctx, &what).1, alone, "one tab is the window");
        st.tabs.insert(1, (0..3).map(tab).collect());
        assert_eq!(size(&st, ctx, &what).1, alone + SAYS + 3.0 * TAB);
        st.tabs.insert(1, (0..200).map(tab).collect());
        assert!(size(&st, ctx, &what).1 <= 678.0);
        ctx.h = 300.0;
        assert_eq!(size(&st, ctx, &what).1, 210.0);
        st.cfg.bar.tabs = false;
        ctx.h = 768.0;
        assert_eq!(size(&st, ctx, &what).1, alone);
    }
    /// `SMOOTH_DRAW=folder` keeps the pictures.
    #[test]
    fn a_folder_with_only_some_links() {
        let mut st = crate::render::demo(true, None, Some(smooth_core::color::rgb(0x7fd6a6)));
        let pin = r"D:\Dropbox".to_string();
        let all = ["1_EV", "2_GAIAFORM", "3_AO", "4_SF", "5_Dinamiza", "Apps", "Camera Uploads"].map(|n| format!(r"D:\Dropbox\{n}"));
        st.cfg.bar.pins = Some(vec![pin.clone()]);
        st.cfg.bar.links = [(pin.clone(), vec![all[0].clone(), all[1].clone(), all[2].clone(), all[3].clone(), r"C:\Other\Plan.xlsx".into()])].into();
        st.cfg.repair();
        st.folders = all.iter().cloned().chain([pin.clone()]).collect();
        st.inside = Some((pin.clone(), all.iter().map(|p| (p.clone(), true)).collect()));
        let v = choices(&st, &pin);
        assert_eq!((v.len(), v[0].0.as_str()), (8, r"C:\Other\Plan.xlsx"), "what is from elsewhere can be taken out here too");
        assert_eq!((st.link_name(&all[0]), st.link_name(r"C:\Other\Plan.xlsx")), ("1_EV".into(), "Plan".into()));
        assert!(matches!(button(&st, &pin).1, Act::Toggle(What::Links(p)) if p == pin));

        let Ok(studio) = smooth_compose::Studio::new() else { return };
        let ctx = Ctx { apps: 0, files: 0, inside: 0, monitor: 1, w: 1920.0, h: 1080.0 };
        for (name, w) in [("links", What::Links(pin.clone())), ("choose", What::Choose(pin.clone()))] {
            let (sw, sh) = size(&st, ctx, &w);
            let mut spots = 0;
            let px = studio.offscreen(sw as u32, sh as u32, 1.0, |p| {
                p.fill(p.area(), 24.0, st.pal.solid);
                let mut ui = Ui { p, st: &st, c: st.pal, out: Default::default(), ctx };
                draw(&mut ui, &w);
                spots += ui.out.spots.len();
                if let Some((r, _)) = ui.out.body {
                    let out = &mut spots;
                    ui.p.inner(r, |p| {
                        let mut ui = Ui { p, st: &st, c: st.pal, out: Default::default(), ctx };
                        body(&mut ui, &w);
                        *out += ui.out.spots.len();
                    });
                }
            });
            // The five and two buttons; the eight and three buttons at most.
            assert!(spots >= 7, "{name}: {spots}");
            if let (Ok(d), Ok(bgra)) = (std::env::var("SMOOTH_DRAW"), px) {
                unsafe {
                    let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
                }
                let p = smooth_platform::image::Pixels { w: sw as u32, h: sh as u32, bgra };
                smooth_platform::image::save_png(&std::path::Path::new(&d).join(format!("folder-{name}.png")), &p).unwrap();
            }
        }
    }
    #[test]
    fn names_of_ones_own_and_a_new_order() {
        let mut st = example();
        let v = |s: &[&str]| s.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let opera = r"C:\a\Opera Air N.exe";
        assert_eq!(st.app_name(opera), "Opera Air N");
        st.cfg.bar.names.insert(opera.into(), "Opera".into());
        assert_eq!((st.app_name(opera), st.given_name(opera), st.link_name(opera)), ("Opera".into(), "Opera Air N".into(), "Opera".into()));
        let list = v(&["a", "b", "c"]);
        st.sorting = Some(v(&["c", "a", "b"]));
        assert_eq!(st.arranged(&list), v(&["c", "a", "b"]));
        st.sorting = Some(v(&["c", "a", "x"]));
        assert_eq!(st.arranged(&list), list, "left over from another group");
    }
}
